//! Policy network load / rows / search (`pnet=`).

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use arena_engine::{
    acting_player, apply, apply_known_legal, deal_plan_world, decode_engine_action,
    encode_f16_array, encode_with_vocab, kill_det, kill_roll, legal_actions, play_quick_turn,
    policy_rng, random_policy_json, random_policy_json_with_hand_boosts,
    random_policy_json_with_vocab, to_neutral, vocab, world, Action, AnyPolicy, AttackTarget,
    CardId, ChoiceNode, ChoosePath, EncodingVersion, First, GameConfig, H0Job, JobStep,
    PendingKind, Phase, PlanCandExplain, PlayerId, Policy, PolicyNet, Slot, State, TargetOpt,
    WorldOutcome, BUILTIN_POLICY_NAME, H0,
};

mod common;
use common::*;

fn tiny_json() -> String {
    random_policy_json(1, 16, 8, 12, 10, 6, 32, 4)
}

/// Writes a file once for all tests of this process. They run side by side, and writing it again would empty it
/// under a test that is just reading it.
fn write_once(name: &str, text: impl FnOnce() -> String) -> PathBuf {
    static WRITTEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let path = std::env::temp_dir().join(format!("arena-pnet-{}-{name}", std::process::id()));
    let mut written = WRITTEN.lock().expect("a write failed");
    if written.insert(name.to_string()) {
        fs::write(&path, text()).expect("write");
    }
    path
}

fn write_tiny() -> PathBuf {
    write_once("tiny.json", tiny_json)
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
}

#[test]
fn builtin_policy_loads_once() {
    let net = PolicyNet::load_named(BUILTIN_POLICY_NAME).expect("builtin");
    let again = PolicyNet::load_named(BUILTIN_POLICY_NAME).expect("again");
    assert!(Arc::ptr_eq(&net, &again));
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

    for pk in [8u32, 24] {
        let mut pnet_bot = parse_h0(&pnet_spec(&path_s, pk));
        pnet_bot.keep_line = true;
        let t0 = Instant::now();
        let n = 6u32;
        for i in 0..n {
            let mut pos = st.clone();
            let _ = play_quick_turn(&db, &mut pos, &mut pnet_bot, 50 + u64::from(i));
        }
        let ms = t0.elapsed().as_secs_f64() * 1e3 / f64::from(n);
        eprintln!("play_quick_turn pnet pk={pk}: {ms:.2} ms");
    }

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

    let (model, bot) = write_pnet_bot(8);
    let model_s = model.display().to_string();
    let bot_s = bot.display().to_string();
    let part_c = format!(
        "h0:k=4,alloc=world,threads=1,tt=0,deal=block,pnet={model_s},endpts=h0-endpts-quick-v3,pk=24,tkill=0,plans=12,planw=4,planin=12,rounds=2,roundw=32,roundp=8,roundin=12,roundbot={bot_s}"
    );
    let mut total = 0.0f64;
    let npos = 10u32;
    for i in 0..npos {
        let st = midgame(&db, 100 + u64::from(i) * 17);
        let legal = legal_actions(&db, &st);
        if legal.len() < 2 {
            continue;
        }
        let mut h = parse_h0(&part_c);
        let t0 = Instant::now();
        let _ = h.choose(&db, &st, &legal, &mut policy_rng(9));
        total += t0.elapsed().as_secs_f64();
        eprintln!(
            "part C pos {i}: {:.1} ms  rounds_searches={} plans_looks={}",
            t0.elapsed().as_secs_f64() * 1e3,
            h.stats.rounds_searches,
            h.stats.plans_looks
        );
    }
    eprintln!(
        "part C total (up to {npos} midgames): {:.1} ms",
        total * 1e3
    );
}

fn write_pnet_bot(pk: u32) -> (PathBuf, PathBuf) {
    let model = write_tiny();
    let bot = write_once(&format!("bot-{pk}.txt"), || {
        pnet_spec(&model.display().to_string(), pk)
    });
    (model, bot)
}

fn bonus_active(db: &arena_engine::CardDb, seed: u64) -> State {
    let mut st = started(db, seed);
    let me = acting_player(&st);
    {
        let p = st.player_mut(me);
        p.is_second = true;
        p.turns_taken = 2;
        p.bonus_pp.early_charge = true;
        p.bonus_pp.active = true;
        p.bonus_pp.locked = false;
    }
    st
}

fn count_bonus_pp(line: &[Action]) -> usize {
    line.iter().filter(|a| matches!(a, Action::BonusPp)).count()
}

fn pol_line_legal(
    db: &arena_engine::CardDb,
    world: &State,
    who: PlayerId,
    acts: &[arena_engine::NeutralAction],
) -> bool {
    let turn = world.turn;
    let mut x = world.clone();
    for n in acts {
        if x.winner.is_some() || matches!(x.phase, Phase::Terminal) {
            return true;
        }
        if acting_player(&x) != who || x.turn != turn {
            return matches!(n, arena_engine::NeutralAction::EndTurn { .. });
        }
        if arena_engine::apply_neutral(db, &mut x, n).is_err() {
            return false;
        }
    }
    true
}

fn drive_job_pnet(
    spec: &str,
    db: &arena_engine::CardDb,
    st: &State,
    seed: u64,
    workers: u32,
) -> (usize, Option<f32>) {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, value } => return (index as usize, value),
            JobStep::Kill { roll } => {
                if roll {
                    let out = kill_roll(db, st, spec, seed).expect("kill_roll");
                    step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
                } else {
                    let out = kill_det(db, st, spec, seed).expect("kill_det");
                    step = job.provide_kill_det(db, out).expect("provide_kill_det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Worlds { budgets } => {
                let mut outs: Vec<WorldOutcome> = Vec::with_capacity(budgets.len());
                let order: Vec<usize> = if workers > 1 {
                    let mut o: Vec<usize> = (0..budgets.len()).collect();
                    o.sort_by_key(|&i| (i % workers as usize, usize::MAX - i));
                    o
                } else {
                    (0..budgets.len()).collect()
                };
                let mut by_r = vec![None; budgets.len()];
                for r in order {
                    by_r[r] = Some(world(db, st, spec, seed, r, budgets[r]).expect("world"));
                }
                for slot in by_r {
                    outs.push(slot.expect("world r"));
                }
                step = job.finish(db, &outs).expect("finish");
            }
            JobStep::Tasks {
                plan_seed,
                plans,
                tasks,
                ..
            } => {
                let decoded: Vec<Vec<Action>> = plans
                    .iter()
                    .map(|p| {
                        p.iter()
                            .map(|s| decode_engine_action(s).expect("plan action"))
                            .collect()
                    })
                    .collect();
                let n = tasks.len();
                let mut values = vec![0.0f32; n];
                let mut order: Vec<usize> = (0..n).collect();
                if workers > 1 {
                    order.sort_by_key(|&i| (i % workers as usize, usize::MAX - i));
                }
                for i in order {
                    let t = &tasks[i];
                    let plan = &decoded[t.plan as usize];
                    values[i] = if t.stage >= 2 && t.stage % 2 == 0 {
                        arena_engine::rounds_look_world(spec, db, st, plan, plan_seed, t.world)
                            .expect("rounds look")
                    } else {
                        arena_engine::plans_look_world(spec, db, st, plan, plan_seed, t.world)
                            .expect("plans look")
                    };
                }
                step = job
                    .provide_tasks(db, &values, false)
                    .expect("provide_tasks");
            }
        }
    }
}

fn drive_job_pnet_explain(
    spec: &str,
    db: &arena_engine::CardDb,
    st: &State,
    seed: u64,
    workers: u32,
    net: Option<Arc<PolicyNet>>,
) -> (usize, Option<f32>, Option<arena_engine::ExplainRecord>) {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    if let Some(net) = net {
        job.inject_pnet(net, true);
    }
    job.arm_explain();
    loop {
        match step {
            JobStep::Done { index, value } => {
                let rec = job.take_explain();
                return (index as usize, value, rec);
            }
            JobStep::Kill { roll } => {
                if roll {
                    let out = kill_roll(db, st, spec, seed).expect("kill_roll");
                    step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
                } else {
                    let out = kill_det(db, st, spec, seed).expect("kill_det");
                    step = job.provide_kill_det(db, out).expect("provide_kill_det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Worlds { budgets } => {
                let mut outs: Vec<WorldOutcome> = Vec::with_capacity(budgets.len());
                let order: Vec<usize> = if workers > 1 {
                    let mut o: Vec<usize> = (0..budgets.len()).collect();
                    o.sort_by_key(|&i| (i % workers as usize, usize::MAX - i));
                    o
                } else {
                    (0..budgets.len()).collect()
                };
                let mut by_r = vec![None; budgets.len()];
                for r in order {
                    by_r[r] = Some(world(db, st, spec, seed, r, budgets[r]).expect("world"));
                }
                for slot in by_r {
                    outs.push(slot.expect("world r"));
                }
                step = job.finish(db, &outs).expect("finish");
            }
            JobStep::Tasks {
                plan_seed,
                plans,
                tasks,
                ..
            } => {
                let decoded: Vec<Vec<Action>> = plans
                    .iter()
                    .map(|p| {
                        p.iter()
                            .map(|s| decode_engine_action(s).expect("plan action"))
                            .collect()
                    })
                    .collect();
                let n = tasks.len();
                let mut values = vec![0.0f32; n];
                let mut order: Vec<usize> = (0..n).collect();
                if workers > 1 {
                    order.sort_by_key(|&i| (i % workers as usize, usize::MAX - i));
                }
                for i in order {
                    let t = &tasks[i];
                    let plan = &decoded[t.plan as usize];
                    values[i] = if t.stage >= 2 && t.stage % 2 == 0 {
                        arena_engine::rounds_look_world(spec, db, st, plan, plan_seed, t.world)
                            .expect("rounds look")
                    } else {
                        arena_engine::plans_look_world(spec, db, st, plan, plan_seed, t.world)
                            .expect("plans look")
                    };
                }
                step = job
                    .provide_tasks(db, &values, false)
                    .expect("provide_tasks");
            }
        }
    }
}

fn recorded_positions(db: &arena_engine::CardDb, want: usize) -> Vec<(String, State, u64)> {
    let moments: &[(&str, &str, usize)] = &[
        ("review13", "4984932781931433298-b4973563.json", 27),
        ("review13", "4984932781931433298-b4973563.json", 45),
        ("review14", "14600367900189587136-d90f8eb2.json", 69),
        ("review14", "14600367900189587136-d90f8eb2.json", 40),
        ("review14", "6598261483642061665-d90f8eb2.json", 27),
        ("review14", "6598261483642061665-d90f8eb2.json", 52),
        ("review14", "6598261483642061665-d90f8eb2.json", 91),
        ("review14", "12644260486301391828-d90f8eb2.json", 15),
        ("review11", "3505567890135518157-104cf827.json", 20),
        ("review12", "4280399497766595080-104cf827.json", 20),
        ("review5", "10436817046835498199-5ce21003.json", 20),
    ];
    let mut out = Vec::new();
    for &(review, name, ply) in moments {
        if out.len() >= want {
            break;
        }
        let root = repo_root().join("py/tests/fixtures").join(review);
        let nested = root.join("games").join(name);
        let path = if nested.exists() {
            nested
        } else {
            root.join(name)
        };
        if !path.exists() {
            continue;
        }
        let cap: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("read")).expect("json");
        let Ok(st) = replay_capture_to_ply(db, &cap, ply) else {
            continue;
        };
        if matches!(st.phase, Phase::Mulligan { .. } | Phase::Terminal) {
            continue;
        }
        if legal_actions(db, &st).len() < 2 {
            continue;
        }
        let seed = cap["seed"]
            .as_u64()
            .or_else(|| cap["seed"].as_str().and_then(|s| s.parse().ok()))
            .unwrap_or(1);
        out.push((format!("{review}/{name}@{ply}"), st, seed));
    }
    out
}

#[test]
fn drawn_turn_skips_cancel_bonus_pp() {
    let db = load_db();
    let path = write_tiny();
    let path_s = path.display().to_string();
    let st = bonus_active(&db, 9);
    let me = acting_player(&st);
    let legal = legal_actions(&db, &st);
    assert!(
        legal.iter().any(|a| matches!(a, Action::BonusPp)),
        "active bonus must still be legal to toggle, got {legal:?}"
    );
    let mut h = parse_h0(&pnet_spec(&path_s, 24));
    h.arm_explain();
    let _ = h.choose(&db, &st, &legal, &mut policy_rng(3));
    if let Some(line) = h.last_line.as_ref() {
        assert!(
            count_bonus_pp(line) <= 1,
            "drawn line toggled BonusPp twice: {line:?}"
        );
    }
    if let Some(rec) = h.take_explain() {
        if let Some(d) = rec.drawn {
            let n = d
                .line
                .iter()
                .filter(|a| matches!(a, arena_engine::NeutralAction::BonusPp { .. }))
                .count();
            assert!(n <= 1, "drawn explain toggled BonusPp twice");
        }
    }
    let mut pos = st.clone();
    let mut bot = parse_h0(&pnet_spec(&path_s, 24));
    let (_, played) = play_quick_turn(&db, &mut pos, &mut bot, 11);
    assert!(
        played.len() < 100,
        "play_quick_turn did not end ({} actions)",
        played.len()
    );
    assert!(
        count_bonus_pp(&played) <= 1,
        "quick turn toggled BonusPp twice: {played:?}"
    );
    let _ = me;
}

#[test]
fn planpol_lines_in_list() {
    let db = load_db();
    let (model, bot) = write_pnet_bot(8);
    let bot_s = bot.display().to_string();
    let model_s = model.display().to_string();
    let base = format!(
        "h0:nodes=80,k=2,alloc=world,threads=1,tt=0,deal=block,plans=4,planw=2,planin=4,rounds=1,roundw=4,roundp=2,roundin=4,roundbot={bot_s}"
    );
    let on = format!("{base},planpol=2,planpoln=4,planpolk=8");
    let h_on = parse_h0(&on);
    assert_eq!(h_on.planpol, 2);
    assert_eq!(h_on.planpoln, 4);
    assert_eq!(h_on.planpolk, 8);
    let printed = AnyPolicy::H0(h_on.clone()).spec();
    assert!(printed.contains("planpol=2"), "{printed}");
    assert!(printed.contains("planpoln=4"), "{printed}");
    assert!(printed.contains("planpolk=8"), "{printed}");
    let off = parse_h0(&format!("{base},planpol=0"));
    assert!(!AnyPolicy::H0(off).spec().contains("planpol="));

    let mut saw_pol = false;
    for seed in 21u64..40 {
        let st = midgame(&db, seed);
        let legal = legal_actions(&db, &st);
        if legal.len() < 2
            || !matches!(st.phase, Phase::Main | Phase::Combat | Phase::Choice { .. })
        {
            continue;
        }
        let mut a = parse_h0(&on);
        let mut b = parse_h0(&base);
        a.arm_explain();
        let ia = a.choose(&db, &st, &legal, &mut policy_rng(7));
        let ib = b.choose(&db, &st, &legal, &mut policy_rng(7));
        let _ = (ia, ib);
        let me = acting_player(&st);
        let plan_seed = a.last_plan_seed();
        if let Some(rec) = a.take_explain() {
            if let Some(pe) = rec.plans {
                let mut seen = std::collections::HashSet::new();
                for c in &pe.candidates {
                    if c.src.as_deref() != Some("pol") {
                        continue;
                    }
                    saw_pol = true;
                    let key = format!("{:?}", c.actions);
                    assert!(seen.insert(key), "duplicate pol line");
                    let bpp = c
                        .actions
                        .iter()
                        .filter(|n| matches!(n, arena_engine::NeutralAction::BonusPp { .. }))
                        .count();
                    assert!(bpp <= 1, "pol line toggled BonusPp twice");
                    let mut ok = false;
                    for w in 0..2u32 {
                        let world = deal_plan_world(
                            &a,
                            &st,
                            me,
                            plan_seed,
                            5000 + w,
                            None,
                            false,
                            None,
                            None,
                        );
                        if pol_line_legal(&db, &world, me, &c.actions) {
                            ok = true;
                            break;
                        }
                    }
                    assert!(ok, "pol line illegal in its worlds: {:?}", c.actions);
                }
            }
        }
        let mut shuffled = st.clone();
        {
            let opp = me.opponent();
            let p = shuffled.player_mut(opp);
            p.hand.reverse();
            p.deck.reverse();
        }
        let mut ha = parse_h0(&on);
        let mut hb = parse_h0(&on);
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
            "hidden cards must not change the planpol choice"
        );
        if saw_pol {
            break;
        }
    }
    assert!(saw_pol, "no pol lines in the list");
    let _ = model_s;
}

#[test]
fn pnet_plans_native_job_threads_kill_and_bonus() {
    let db = load_db();
    let (model, bot) = write_pnet_bot(8);
    let model_s = model.display().to_string();
    let bot_s = bot.display().to_string();
    let spec = format!(
        "h0:k=2,alloc=world,threads=1,tt=0,deal=block,pnet={model_s},endpts=h0-endpts-quick-v3,pk=8,tkill=0,plans=4,planw=2,planin=4,rounds=1,roundw=4,roundp=2,roundin=4,roundbot={bot_s}"
    );
    let spec4 = spec.replace("threads=1", "threads=4");
    let mut matched = 0u32;
    for seed in 21u64..45 {
        let st = midgame(&db, seed);
        let legal = legal_actions(&db, &st);
        if legal.len() < 2
            || !matches!(st.phase, Phase::Main | Phase::Combat | Phase::Choice { .. })
        {
            continue;
        }
        let mut h1 = parse_h0(&spec);
        h1.arm_explain();
        let n1 = h1.choose(&db, &st, &legal, &mut policy_rng(9));
        let v1 = h1.last_value();
        if let Some(line) = h1.last_line.as_ref() {
            assert!(count_bonus_pp(line) <= 1, "line toggled BonusPp twice");
        }
        if let Some(rec) = h1.take_explain() {
            if let Some(pe) = rec.plans {
                for c in pe.candidates {
                    let n = c
                        .actions
                        .iter()
                        .filter(|a| matches!(a, arena_engine::NeutralAction::BonusPp { .. }))
                        .count();
                    assert!(n <= 1, "plan toggled BonusPp twice");
                }
            }
        }
        let mut h4 = parse_h0(&spec4);
        let n4 = h4.choose(&db, &st, &legal, &mut policy_rng(9));
        assert_eq!(n1, n4, "threads 1 vs 4");
        assert_eq!(v1.map(f32::to_bits), h4.last_value().map(f32::to_bits));
        let (j1, jv1) = drive_job_pnet(&spec, &db, &st, 9, 1);
        let (j4, jv4) = drive_job_pnet(&spec, &db, &st, 9, 4);
        assert_eq!(j1, n1, "job 1 vs native");
        assert_eq!(j4, n1, "job 4 vs native");
        assert_eq!(jv1.map(f32::to_bits), v1.map(f32::to_bits));
        assert_eq!(jv4.map(f32::to_bits), v1.map(f32::to_bits));
        matched += 1;
        if matched >= 3 {
            break;
        }
    }
    assert!(matched >= 1, "no midgame position for part C identity");

    let mut win = started(&db, 4);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    win.player_mut(me).hand.clear();
    put_field(&db, &mut win, me, "88001110");
    win.player_mut(opp).leader_defense = 1;
    give_pp(&mut win, me, 0, 1);
    let legal = legal_actions(&db, &win);
    let kill_spec = format!(
        "h0:k=2,alloc=world,threads=1,tt=0,deal=block,pnet={model_s},endpts=h0-endpts-quick-v3,pk=8,tkill=50,plans=4,planw=2,rounds=1,roundw=4,roundp=2,roundbot={bot_s}"
    );
    let mut h = parse_h0(&kill_spec);
    let idx = h.choose(&db, &win, &legal, &mut policy_rng(2));
    assert!(
        matches!(
            legal[idx],
            Action::Attack {
                target: AttackTarget::Leader,
                ..
            }
        ),
        "kill search must still take the win, got {:?}",
        legal[idx]
    );
}

#[test]
fn play_quick_turn_pnet_games_end() {
    let db = load_db();
    let path = write_tiny();
    let spec = pnet_spec(&path.display().to_string(), 8);
    let a = meta_deck("meta-rune-test-subject");
    let b = meta_deck("meta-sword-rally");
    for seed in 1u64..=200 {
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
        let mut half = 0u32;
        while st.winner.is_none() && half < 400 {
            if matches!(st.phase, Phase::Mulligan { .. }) {
                let legal = legal_actions(&db, &st);
                if legal.is_empty() {
                    break;
                }
                let _ = apply(&db, &mut st, legal[0].clone());
                continue;
            }
            let mut bot = parse_h0(&spec);
            let (_, played) = play_quick_turn(
                &db,
                &mut st,
                &mut bot,
                seed.wrapping_mul(3) + u64::from(half),
            );
            assert!(
                played.len() < 100,
                "seed {seed} half {half}: turn did not end ({} actions)",
                played.len()
            );
            assert!(
                count_bonus_pp(&played) <= 1,
                "seed {seed} half {half}: BonusPp twice"
            );
            half += 1;
        }
        assert!(
            half < 400,
            "seed {seed}: game reached 400 half-turns without ending"
        );
    }
}

#[test]
fn pnet_plans_end_planpol_native_equals_job() {
    let db = load_recorded_db();
    let cases = recorded_positions(&db, 8);
    assert!(
        cases.len() >= 3,
        "need recorded positions, got {}",
        cases.len()
    );
    let (model, bot) = write_pnet_bot(8);
    let model_s = model.display().to_string();
    let bot_s = bot.display().to_string();
    let spec = format!(
        "h0:k=2,alloc=world,threads=1,tt=0,deal=block,pnet={model_s},endpts=h0-endpts-quick-v3,pk=8,tkill=0,plans=4,planw=2,planin=4,rounds=1,roundw=4,roundp=2,roundin=4,roundbot={bot_s},planpol=2,endw=16,endp=2"
    );
    let net = PolicyNet::from_json(&tiny_json()).expect("net");
    let mut n = 0u32;
    for (label, st, seed) in &cases {
        let legal = legal_actions(&db, st);
        if legal.len() < 2 || matches!(st.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let mut h = parse_h0(&spec);
        h.inject_pnet(net.clone(), true);
        h.arm_explain();
        let idx = h.choose(&db, st, &legal, &mut policy_rng(*seed));
        let v = h.last_value();
        let rec = h.take_explain().expect("native explain");
        let pe = rec.plans.expect("native plans");
        let (jidx, jv, jrec) = drive_job_pnet_explain(&spec, &db, st, *seed, 1, Some(net.clone()));
        assert_eq!(jidx, idx, "{label} action");
        assert_eq!(jv.map(f32::to_bits), v.map(f32::to_bits), "{label} value");
        let jpe = jrec.expect("job explain").plans.expect("job plans");
        assert_eq!(
            jpe.candidates.len(),
            pe.candidates.len(),
            "{label} n cands native={} job={}",
            pe.candidates.len(),
            jpe.candidates.len()
        );
        for (i, (a, b)) in pe.candidates.iter().zip(jpe.candidates.iter()).enumerate() {
            assert_eq!(a.src, b.src, "{label} cand[{i}] src");
            assert_eq!(
                a.round_mean.map(f32::to_bits),
                b.round_mean.map(f32::to_bits),
                "{label} cand[{i}] round_mean"
            );
            assert_eq!(
                a.round_count, b.round_count,
                "{label} cand[{i}] round_count"
            );
            assert_eq!(
                a.end_mean.map(f32::to_bits),
                b.end_mean.map(f32::to_bits),
                "{label} cand[{i}] end_mean"
            );
            assert_eq!(a.end_count, b.end_count, "{label} cand[{i}] end_count");
        }
        let nend = pe.rounds.as_ref().and_then(|r| r.end.as_ref());
        let jend = jpe.rounds.as_ref().and_then(|r| r.end.as_ref());
        match (nend, jend) {
            (None, None) => {}
            (Some(a), Some(b)) => {
                assert_eq!(a.games, b.games, "{label} end games");
                assert_eq!(a.worlds, b.worlds, "{label} end worlds");
                assert_eq!(a.stopped, b.stopped, "{label} end stopped");
            }
            (a, b) => panic!("{label} end stage native={a:?} job={b:?}"),
        }
        n += 1;
        if n >= 3 {
            break;
        }
    }
    assert!(n >= 3, "need 3 recorded positions, got {n}");
}

/// Current `py/serve.py` Full strength. `plan_lines_positions.txt` has only four
/// POSITION blocks, so identity uses the same recorded review fixtures as the
/// other planpol native=job tests (11 moments).
const SERVED_STRONG: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=256,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1";
const SERVED_MAX: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=512,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=96,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=20,endcost=0.00005,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=32,endearly=3,lostrace=1,trim=1,rsync=1";

fn patch_h0_keys(spec: &str, pairs: &[(&str, &str)]) -> String {
    let spec = spec.trim();
    assert!(spec.starts_with("h0:"), "{spec}");
    let mut parts: Vec<String> = spec[3..]
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    for &(key, val) in pairs {
        let mut found = false;
        for p in &mut parts {
            if p.split('=').next() == Some(key) {
                *p = format!("{key}={val}");
                found = true;
                break;
            }
        }
        if !found {
            parts.push(format!("{key}={val}"));
        }
    }
    format!("h0:{}", parts.join(","))
}

fn cheap_served_policy(spec: &str, extra: &[(&str, &str)]) -> String {
    let mut pairs = vec![
        ("nodes", "2000"),
        ("threads", "1"),
        ("roundw", "16"),
        ("plans", "8"),
        ("planw", "4"),
        ("planpol", "2"),
        ("endw", "16"),
        ("endp", "2"),
        ("endscreen", "4"),
    ];
    pairs.extend_from_slice(extra);
    patch_h0_keys(spec, &pairs)
}

fn cand_key(c: &PlanCandExplain) -> (Option<String>, Option<u32>, u32) {
    (c.src.clone(), c.round_mean.map(f32::to_bits), c.round_count)
}

fn assert_native_equals_job_cands(
    spec: &str,
    db: &arena_engine::CardDb,
    st: &State,
    seed: u64,
    label: &str,
) -> bool {
    let legal = legal_actions(db, st);
    let mut h = parse_h0(spec);
    h.arm_explain();
    let idx = h.choose(db, st, &legal, &mut policy_rng(seed));
    let v = h.last_value();
    let rec = h.take_explain().expect("native explain");
    let Some(pe) = rec.plans else {
        return false;
    };
    let (jidx, jv, jrec) = drive_job_pnet_explain(spec, db, st, seed, 1, None);
    assert_eq!(jidx, idx, "{label} action");
    assert_eq!(jv.map(f32::to_bits), v.map(f32::to_bits), "{label} value");
    let jpe = jrec.expect("job explain").plans.expect("job plans");
    if pe.candidates.len() != jpe.candidates.len() {
        panic!(
            "{label} n cands native={} {:?} job={} {:?}",
            pe.candidates.len(),
            pe.candidates.iter().map(cand_key).collect::<Vec<_>>(),
            jpe.candidates.len(),
            jpe.candidates.iter().map(cand_key).collect::<Vec<_>>(),
        );
    }
    for (i, (a, b)) in pe.candidates.iter().zip(jpe.candidates.iter()).enumerate() {
        assert_eq!(a.src, b.src, "{label} cand[{i}] src");
        assert_eq!(
            a.round_mean.map(f32::to_bits),
            b.round_mean.map(f32::to_bits),
            "{label} cand[{i}] round_mean"
        );
        assert_eq!(
            a.round_count, b.round_count,
            "{label} cand[{i}] round_count"
        );
        if a.end_mean.is_some() || b.end_mean.is_some() || a.end_count != 0 || b.end_count != 0 {
            assert_eq!(
                a.end_mean.map(f32::to_bits),
                b.end_mean.map(f32::to_bits),
                "{label} cand[{i}] end_mean"
            );
            assert_eq!(a.end_count, b.end_count, "{label} cand[{i}] end_count");
        }
    }
    true
}

#[cfg_attr(debug_assertions, ignore = "release: cheap served Full native=job")]
#[test]
fn served_policy_full_native_equals_job() {
    let db = load_recorded_db();
    let cases = recorded_positions(&db, 11);
    let spec = cheap_served_policy(SERVED_STRONG, &[]);
    let mut n = 0u32;
    for (label, st, seed) in &cases {
        let legal = legal_actions(&db, st);
        if legal.len() < 2 || matches!(st.phase, Phase::Mulligan { .. }) {
            continue;
        }
        if assert_native_equals_job_cands(&spec, &db, st, *seed, label) {
            n += 1;
            if n >= 10 {
                break;
            }
        }
    }
    assert!(n >= 10, "need 10 recorded positions, got {n}");
}

#[cfg_attr(debug_assertions, ignore = "release: cheap served Max native=job")]
#[test]
fn served_policy_max_native_equals_job() {
    let db = load_recorded_db();
    let cases = recorded_positions(&db, 11);
    let spec = cheap_served_policy(SERVED_MAX, &[("endw", "16")]);
    let mut n = 0u32;
    for (label, st, seed) in &cases {
        let legal = legal_actions(&db, st);
        if legal.len() < 2 || matches!(st.phase, Phase::Mulligan { .. }) {
            continue;
        }
        if assert_native_equals_job_cands(&spec, &db, st, *seed, label) {
            n += 1;
            if n >= 3 {
                break;
            }
        }
    }
    assert!(n >= 3, "need 3 recorded positions, got {n}");
}

fn face_kill_state(db: &arena_engine::CardDb) -> State {
    let mut win = started(db, 4);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    win.player_mut(me).hand.clear();
    put_field(db, &mut win, me, "88001110");
    win.player_mut(opp).leader_defense = 1;
    give_pp(&mut win, me, 0, 1);
    win
}

fn is_face_kill(a: &Action) -> bool {
    matches!(
        a,
        Action::Attack {
            target: AttackTarget::Leader,
            ..
        }
    )
}

/// Tiny net whose EndTurn kind is boosted and face-attack kind is suppressed,
/// so the greedy draw misses a lethal attack.
fn endturn_biased_net() -> std::sync::Arc<PolicyNet> {
    let mut v: serde_json::Value = serde_json::from_str(&tiny_json()).expect("tiny json");
    let kdim = 4;
    let n_kinds = 15;
    let a = 10;
    let e = 8;
    let num = 18;
    let act_in = kdim + 2 * e + num;
    let mut kind = vec![0.0f32; n_kinds * kdim];
    for t in 0..kdim {
        kind[14 * kdim + t] = 20.0;
        kind[2 * kdim + t] = -20.0;
    }
    let mut actw = vec![0.0f32; a * act_in];
    for i in 0..a {
        for t in 0..kdim {
            actw[i * act_in + t] = 1.0;
        }
    }
    v["arrays"]["kind"] = encode_f16_array(&kind, &[n_kinds, kdim]);
    v["arrays"]["actw"] = encode_f16_array(&actw, &[a, act_in]);
    v["arrays"]["actb"] = encode_f16_array(&vec![0.0; a], &[a]);
    PolicyNet::from_json(&v.to_string()).expect("biased net")
}

#[test]
fn tknear_zero_prints_and_plays_as_before() {
    let with = parse_h0("h0:k=1,pnet=h0-policy-v1,endpts=h0-endpts-quick-v3,pk=8,tknear=0");
    let without = parse_h0("h0:k=1,pnet=h0-policy-v1,endpts=h0-endpts-quick-v3,pk=8");
    assert_eq!(with.tknear, 0);
    assert_eq!(without.tknear, 0);
    let printed = AnyPolicy::H0(with.clone()).spec();
    assert!(!printed.contains("tknear"), "{printed}");
    assert_eq!(printed, AnyPolicy::H0(without.clone()).spec());

    let db = load_db();
    let st = midgame(&db, 21);
    let legal = legal_actions(&db, &st);
    assert!(legal.len() >= 2);
    let spec0 = "h0:k=1,pnet=h0-policy-v1,endpts=h0-endpts-quick-v3,pk=8,tkill=50,tknear=0";
    let spec = "h0:k=1,pnet=h0-policy-v1,endpts=h0-endpts-quick-v3,pk=8,tkill=50";
    let mut a = parse_h0(spec0);
    let mut b = parse_h0(spec);
    let ia = a.choose(&db, &st, &legal, &mut policy_rng(9));
    let ib = b.choose(&db, &st, &legal, &mut policy_rng(9));
    assert_eq!(ia, ib);
    assert_eq!(a.last_path(), b.last_path());
    assert_eq!(
        a.last_value().map(f32::to_bits),
        b.last_value().map(f32::to_bits)
    );

    let win = face_kill_state(&db);
    let legal = legal_actions(&db, &win);
    let mut a = parse_h0(spec0);
    let mut b = parse_h0(spec);
    let ia = a.choose(&db, &win, &legal, &mut policy_rng(2));
    let ib = b.choose(&db, &win, &legal, &mut policy_rng(2));
    assert_eq!(ia, ib);
    assert_eq!(a.last_path(), Some(ChoosePath::TakeKill));
    assert_eq!(b.last_path(), Some(ChoosePath::TakeKill));
    assert!(is_face_kill(&legal[ia]));
}

#[test]
fn tknear_takes_kill_draws_missed() {
    let db = load_db();
    let win = face_kill_state(&db);
    let legal = legal_actions(&db, &win);
    assert!(
        legal.iter().any(is_face_kill),
        "need a face attack, got {legal:?}"
    );
    let net = endturn_biased_net();
    let mut miss = parse_h0("h0:k=1,pnet=h0-policy-v1,endpts=h0-endpts-quick-v3,pk=1,tkill=0");
    miss.inject_pnet(net.clone(), true);
    let mut pos0 = win.clone();
    let _ = play_quick_turn(&db, &mut pos0, &mut miss, 2);
    assert_ne!(
        pos0.winner,
        Some(PlayerId::A),
        "draws must miss the kill, path={:?} line={:?}",
        miss.last_path(),
        miss.last_line
    );
    let mut bot = parse_h0("h0:k=1,pnet=h0-policy-v1,endpts=h0-endpts-quick-v3,pk=1,tkill=50");
    bot.inject_pnet(net, true);
    bot.tknear = 4;
    let mut pos = win.clone();
    let (searches, played) = play_quick_turn(&db, &mut pos, &mut bot, 2);
    assert_eq!(bot.last_path(), Some(ChoosePath::TakeKill));
    assert!(
        played.first().is_some_and(is_face_kill),
        "take_kill first action {:?}",
        played.first()
    );
    assert!(bot.last_line.as_ref().is_some_and(|l| !l.is_empty()));
    assert!(bot.stats.own_solver_calls >= 1);
    assert!(bot.stats.own_solver_taken >= 1);
    assert_eq!(
        searches, 1,
        "quick bot must play the kill line without another search"
    );
    assert_eq!(pos.winner, Some(PlayerId::A));
}

#[test]
fn tknear_skips_kill_search_when_far() {
    let db = load_db();
    let mut st = started(&db, 4);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    put_field(&db, &mut st, me, "88001110");
    st.player_mut(opp).leader_defense = 20;
    let legal = legal_actions(&db, &st);
    assert!(legal.len() >= 2);
    let mut h =
        parse_h0("h0:k=1,pnet=h0-policy-v1,endpts=h0-endpts-quick-v3,pk=8,tkill=300,tknear=4");
    let _ = h.choose(&db, &st, &legal, &mut policy_rng(3));
    assert_eq!(
        h.stats.own_solver_calls,
        0,
        "far from a kill: path {:?} value {:?}",
        h.last_path(),
        h.last_value()
    );
}

#[cfg_attr(debug_assertions, ignore = "release: cheap served Full native=job")]
#[test]
fn quick_v5_native_equals_job() {
    let db = load_recorded_db();
    let cases = recorded_positions(&db, 11);
    let spec = cheap_served_policy(SERVED_STRONG, &[]);
    let mut n = 0u32;
    for (label, st, seed) in &cases {
        let legal = legal_actions(&db, st);
        if legal.len() < 2 || matches!(st.phase, Phase::Mulligan { .. }) {
            continue;
        }
        if assert_native_equals_job_cands(&spec, &db, st, *seed, &format!("v5 {label}")) {
            n += 1;
            if n >= 3 {
                break;
            }
        }
    }
    assert!(
        n >= 3,
        "need 3 recorded positions with new h0-quick-v5, got {n}"
    );
    let v5 = parse_h0(arena_engine::BUILTIN_QUICK_V5_SPEC);
    assert_eq!(v5.tkill, 300);
    assert_eq!(v5.tknear, 4);
    let printed = AnyPolicy::H0(v5).spec();
    assert!(printed.contains("tkill=300"), "{printed}");
    assert!(printed.contains("tknear=4"), "{printed}");
}

fn rune_spellboost_obs(want: usize) -> Vec<(Vec<f32>, Vec<u32>)> {
    let db = load_db();
    let rune = load_deck_file(repo_root().join("oracle/decks/s11-rune-spell.json"));
    let other = load_deck_file(repo_root().join("oracle/decks/s11-dragon-fennie.json"));
    let mut out = Vec::new();
    for seed in 1u64..400 {
        if out.len() >= want {
            break;
        }
        let Ok(mut st) = arena_engine::new_game(
            &db,
            GameConfig {
                seed: 11_001 + seed * 19,
                deck_a: rune.clone(),
                deck_b: other.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        skip_mull(&db, &mut st);
        let mut rng = policy_rng(seed.wrapping_mul(41) + 3);
        for _ in 0..80 {
            if out.len() >= want {
                break;
            }
            if matches!(st.phase, Phase::Terminal) {
                break;
            }
            let who = acting_player(&st);
            if who == PlayerId::A
                && st
                    .player(who)
                    .hand
                    .iter()
                    .any(|c| c.card.0 != 0 && c.spellboost_count > 0)
            {
                let v = vocab(&st);
                let ob = encode_with_vocab(&st, who, &v, EncodingVersion::V3, Some(&db));
                out.push((ob.features, ob.ids));
            }
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            let i = (rng.next_u64() as usize) % legal.len();
            if apply(&db, &mut st, legal[i].clone()).is_err() {
                break;
            }
        }
    }
    out
}

#[test]
fn extra_zone_first_hidden_matches_on_spellboost_hands() {
    let vocab = [
        0u32, 1, 2, 3, 10_031_110, 10_834_110, 11_131_310, 11_134_120,
    ];
    let net = PolicyNet::from_json(&random_policy_json_with_hand_boosts(
        3, 16, 8, 12, 10, 6, 4, &vocab,
    ))
    .expect("14-zone pnet");
    assert_eq!(net.zone_count(), 14);
    let obs = rune_spellboost_obs(20);
    assert!(
        obs.len() >= 20,
        "need 20 s11-rune-spell Spellboost positions, got {}",
        obs.len()
    );
    for (feats, ids) in &obs {
        let dense = net.first_hidden_dense(feats, ids);
        let sparse = net.first_hidden_sparse_obs(feats, ids);
        assert_eq!(dense.len(), sparse.len());
        for (a, b) in dense.iter().zip(&sparse) {
            assert_eq!(a.to_bits(), b.to_bits(), "dense vs sparse first hidden");
        }
        let mut zeroed = feats.clone();
        for i in 108..117 {
            if i < zeroed.len() {
                zeroed[i] = 0.0;
            }
        }
        let without = net.first_hidden_dense(&zeroed, ids);
        let max = dense
            .iter()
            .zip(&without)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            max > 1e-6,
            "own_hand_boosts must change the first hidden (max |Δ|={max})"
        );
    }
}

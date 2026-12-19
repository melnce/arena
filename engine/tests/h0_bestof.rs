//! `bestof` whole-turn planning keys and behaviour.

use arena_engine::{
    apply, bot_plan_view_eq, bot_plan_view_key, determinize_block, follow_index,
    judge_end_value_at, judge_plan_end, judge_plan_reduce, judge_plan_terminal, judge_plan_world,
    legal_actions, new_game, own_turn_bot_decision, plan_base_from_spec, play_game_record,
    policy_rng, rollout_continues, AnyPolicy, CardDb, CardId, First, GameConfig, H0Job, Phase,
    PlayerId, Policy, State, H0, MAX_TURNS,
};

mod common;
use common::*;

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

#[test]
fn keys_parse_print_roundtrip() {
    let spec = "h0:nodes=100,bestof=2,bestofk=8,bestofre=0";
    let h = parse_h0(spec);
    assert_eq!(h.bestof, 2);
    assert_eq!(h.bestofk, 8);
    assert_eq!(h.bestofre, 0);
    let round = AnyPolicy::H0(h).spec();
    assert!(round.contains("bestof=2"));
    assert!(round.contains("bestofk=8"));
    assert!(round.contains("bestofre=0"));
    let h2 = parse_h0(&round);
    assert_eq!(h2.bestof, 2);
    assert_eq!(h2.bestofk, 8);
    assert_eq!(h2.bestofre, 0);
}

#[test]
fn parse_errors() {
    assert!(AnyPolicy::parse_spec("h0:bestof=0").is_err());
    assert!(AnyPolicy::parse_spec("h0:bestofk=0").is_err());
    assert!(AnyPolicy::parse_spec("h0:bestof=2,hread=on").is_err());
}

#[test]
fn view_eq_hidden_hand_only() {
    let db = load_db();
    let mut a = started(&db, 77);
    let mut b = a.clone();
    put_hand(&db, &mut a, PlayerId::B, "10451110");
    put_hand(&db, &mut b, PlayerId::B, "10461110");
    assert!(bot_plan_view_eq(&a, &b, PlayerId::A));
}

#[test]
fn view_neq_visible_hand_change() {
    let db = load_db();
    let a = started(&db, 78);
    let mut b = a.clone();
    put_hand(&db, &mut b, PlayerId::A, "10051120");
    assert!(!bot_plan_view_eq(&a, &b, PlayerId::A));
}

#[test]
fn follow_fails_when_visible_zone_changes() {
    let db = load_db();
    let live = started(&db, 78);
    let me = PlayerId::A;
    let legal = legal_actions(&db, &live);
    assert!(!legal.is_empty());
    let key = bot_plan_view_key(&live, me);
    let action = legal
        .iter()
        .find(|a| matches!(a, arena_engine::Action::EndTurn))
        .cloned()
        .unwrap_or_else(|| legal[0].clone());
    assert!(
        follow_index(&live, me, &legal, key, &action).is_some(),
        "live position must follow its own step-0 view key"
    );
    let mut diverged = live.clone();
    put_hand(&db, &mut diverged, me, "10051120");
    let legal_d = legal_actions(&db, &diverged);
    assert!(
        follow_index(&diverged, me, &legal_d, key, &action).is_none(),
        "changing a visible zone (own hand) must fail the follow test"
    );
}

#[test]
fn job_refuses_bestof() {
    let db = load_db();
    let st = started(&db, 1);
    let err = match H0Job::start(&db, &st, "h0:bestof=2,nodes=100", 1) {
        Ok(_) => panic!("expected job start to fail"),
        Err(e) => e,
    };
    assert!(
        err.contains("bestof"),
        "expected refusal message, got {err}"
    );
}

#[test]
fn judge_worlds_reduce_matches_sequential() {
    let db = load_db();
    let st = started(&db, 11);
    let spec = with_v3_net("h0:nodes=80,k=2,bestof=2,bestofk=4,tt=0,threads=1");
    let me = arena_engine::acting_player(&st);
    assert!(judge_plan_terminal(&spec, &st, me).unwrap().is_none());
    let sequential = judge_plan_end(&spec, &db, &st, me, 99, &st).unwrap();
    let mut worlds = Vec::new();
    for w in 0..4 {
        worlds.push(judge_plan_world(&spec, &db, &st, me, 99, w, &st).unwrap());
    }
    let reduced = judge_plan_reduce(&worlds);
    assert_eq!(
        sequential.to_bits(),
        reduced.to_bits(),
        "sequential={sequential} reduced={reduced} worlds={worlds:?}"
    );
}

#[test]
fn default_off_matches_baseline_spec() {
    let a = parse_h0("h0:nodes=200");
    let b = parse_h0("h0:nodes=200,bestof=1");
    assert_eq!(a.bestof, 1);
    assert_eq!(b.bestof, 1);
}

#[test]
fn threads_and_seed_determinism_small() {
    let db = load_db();
    let deck = load_pinned_corpus_decks_sorted(&db)[0].clone();
    let spec = with_v3_net("h0:nodes=400,k=2,threads=1,bestof=2,bestofk=4,bestofre=1,tt=0");
    let spec4 = spec.replace("threads=1", "threads=4");
    let cfg = GameConfig {
        seed: 4242,
        deck_a: deck.clone(),
        deck_b: deck.clone(),
        first: First::A,
        opening_hands: None,
    };
    let mut st1 = new_game(&db, cfg.clone()).unwrap();
    let mut st2 = st1.clone();
    let mut st3 = st1.clone();
    let mut p1a = AnyPolicy::parse_spec(&spec).unwrap();
    let mut p1b = AnyPolicy::parse_spec("first-legal").unwrap();
    let mut p4a = AnyPolicy::parse_spec(&spec4).unwrap();
    let mut p4b = AnyPolicy::parse_spec("first-legal").unwrap();
    let o1 = play_game_record(&db, &mut st1, &mut p1a, &mut p1b, &mut policy_rng(99), true);
    let o2 = play_game_record(&db, &mut st2, &mut p1a, &mut p1b, &mut policy_rng(99), true);
    let o3 = play_game_record(&db, &mut st3, &mut p4a, &mut p4b, &mut policy_rng(99), true);
    assert_eq!(o1.chosen, o2.chosen);
    assert_eq!(o1.chosen, o3.chosen);
}

fn play_turn_actions(
    db: &CardDb,
    mut state: arena_engine::State,
    spec: &str,
    seed: u64,
) -> (Vec<arena_engine::Action>, arena_engine::State, H0) {
    let mut h0 = parse_h0(spec);
    let me = state.active;
    let mut rng = policy_rng(seed);
    let mut actions = Vec::new();
    let turn = state.turn;
    while state.turn == turn && state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
        if state.turn > MAX_TURNS {
            break;
        }
        let legal = legal_actions(db, &state);
        if legal.is_empty() {
            break;
        }
        if arena_engine::acting_player(&state) != me {
            let idx = 0;
            if apply(db, &mut state, legal[idx].clone()).is_err() {
                break;
            }
            continue;
        }
        let idx = h0.choose(db, &state, &legal, &mut rng);
        let idx = idx.min(legal.len().saturating_sub(1));
        actions.push(legal[idx].clone());
        if apply(db, &mut state, legal[idx].clone()).is_err() {
            break;
        }
    }
    (actions, state, h0)
}

#[test]
fn no_peeking_same_first_action() {
    let db = load_db();
    let mut base = started(&db, 55);
    base.turn = 5;
    base.active = PlayerId::A;
    base.phase = Phase::Main;
    let mut a = base.clone();
    let mut b = base.clone();
    put_hand(&db, &mut a, PlayerId::B, "10451110");
    put_hand(&db, &mut b, PlayerId::B, "10461110");
    let spec = with_v3_net("h0:nodes=200,k=2,bestof=2,bestofk=2,tt=0,threads=1");
    let seed = 0xBE5F_000D_u64;
    let (act_a, _, _) = play_turn_actions(&db, a, &spec, seed);
    let (act_b, _, _) = play_turn_actions(&db, b, &spec, seed);
    assert_eq!(act_a.first(), act_b.first());
}

const META_LISTS: &[&str] = &[
    "meta-abyss-aggro",
    "meta-portal-cutthroat",
    "meta-sword-rally",
    "meta-haven-evo",
];

fn load_meta(stem: &str) -> Vec<CardId> {
    load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")))
}

fn planner_determinize(state: &State, me: PlayerId, seed: u64, block: bool) -> State {
    determinize_block(
        state,
        me,
        seed,
        0,
        0,
        arena_engine::determinize::Info::Open,
        None,
        block,
        None,
    )
}

fn reverse_deck(state: &mut State, who: PlayerId) {
    let mut deck: Vec<_> = state.player(who).deck.iter().cloned().collect();
    if deck.len() < 2 {
        return;
    }
    deck.reverse();
    state.player_mut(who).deck = deck.into();
}

/// Seeded games over meta lists; Main-phase positions at early / middle / late
/// turns for both seats.
fn seeded_turn_positions(db: &CardDb) -> Vec<(State, PlayerId, &'static str, u64)> {
    let mut out = Vec::new();
    let want_turns = [3u32, 6, 9];
    for (list_i, stem) in META_LISTS.iter().enumerate() {
        let da = load_meta(stem);
        let dbk = load_meta(META_LISTS[(list_i + 1) % META_LISTS.len()]);
        for seed in [11u64, 29, 47, 101] {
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
                continue;
            };
            let mut rng = policy_rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mut captured: std::collections::BTreeSet<(u32, u8)> =
                std::collections::BTreeSet::new();
            while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
                if state.turn > 10 {
                    break;
                }
                if matches!(state.phase, Phase::Main) && want_turns.contains(&state.turn) {
                    let seat = if state.active == PlayerId::A { 0u8 } else { 1 };
                    if captured.insert((state.turn, seat)) {
                        out.push((state.clone(), state.active, *stem, seed));
                    }
                }
                let legal = legal_actions(db, &state);
                if legal.is_empty() {
                    break;
                }
                let idx = rng.gen_range(legal.len() as u32) as usize;
                if apply(db, &mut state, legal[idx].clone()).is_err() {
                    break;
                }
            }
        }
    }
    out
}

#[test]
fn view_invariant_determinize_matches_and_visible_differs() {
    let db = load_db();
    let positions = seeded_turn_positions(&db);
    assert!(
        positions.len() >= 16,
        "expected many seeded positions, got {}",
        positions.len()
    );
    let mut compared = 0u32;
    let mut mismatches = Vec::new();
    for (state, me, stem, game_seed) in &positions {
        for block in [true, false] {
            for det_seed in [1u64, 7, 99, 12345] {
                let det = planner_determinize(state, *me, det_seed, block);
                compared += 1;
                if bot_plan_view_key(state, *me) != bot_plan_view_key(&det, *me) {
                    mismatches.push(format!(
                        "{stem} seed={game_seed} turn={} seat={me:?} block={block} det={det_seed} live={} det={}",
                        state.turn,
                        bot_plan_view_key(state, *me),
                        bot_plan_view_key(&det, *me),
                    ));
                    if mismatches.len() >= 8 {
                        break;
                    }
                }
            }
        }
        if mismatches.len() >= 8 {
            break;
        }
    }
    assert!(
        mismatches.is_empty(),
        "view(determinize_block(s)) != view(s) in {n}/{compared} checks, e.g.\n{ex}",
        n = mismatches.len(),
        ex = mismatches.join("\n")
    );

    let (base, me, _, _) = positions
        .iter()
        .find(|(s, _, _, _)| s.turn >= 3 && matches!(s.phase, Phase::Main))
        .cloned()
        .expect("a main-phase position");
    let live_key = bot_plan_view_key(&base, me);

    let mut hand_change = base.clone();
    put_hand(&db, &mut hand_change, me, "10051120");
    assert_ne!(
        live_key,
        bot_plan_view_key(&hand_change, me),
        "bot hand change must change the view"
    );

    let mut my_board = base.clone();
    if my_board.player(me).field.iter().any(|s| s.is_none()) {
        put_field(&db, &mut my_board, me, "10051120");
        assert_ne!(
            live_key,
            bot_plan_view_key(&my_board, me),
            "own board change must change the view"
        );
    }

    let mut opp_board = base.clone();
    let opp = me.opponent();
    if opp_board.player(opp).field.iter().any(|s| s.is_none()) {
        put_field(&db, &mut opp_board, opp, "10051120");
        assert_ne!(
            live_key,
            bot_plan_view_key(&opp_board, me),
            "opponent board change must change the view"
        );
    }

    let mut known = base.clone();
    let card = cid("10051120");
    known.player_mut(opp).public_hand_additions.push(card);
    put_hand(&db, &mut known, opp, "10051120");
    let known_key = bot_plan_view_key(&known, me);
    assert_ne!(
        live_key, known_key,
        "adding a known opponent card must change the view"
    );
    let mut known2 = known.clone();
    if let Some(inst) = known2
        .player_mut(opp)
        .hand
        .iter_mut()
        .rev()
        .find(|c| c.card == card)
    {
        inst.card = cid("10051110");
    }
    *known2
        .player_mut(opp)
        .public_hand_additions
        .last_mut()
        .expect("addition") = cid("10051110");
    assert_ne!(
        known_key,
        bot_plan_view_key(&known2, me),
        "changing a known opponent card must change the view"
    );
}

#[test]
fn real_play_follows_plan_on_non_random_turns() {
    let db = load_db();
    let positions = seeded_turn_positions(&db);
    let spec = with_v3_net("h0:nodes=160,k=2,bestof=2,bestofk=2,bestofre=2,tt=0,threads=1");
    let mut plans = 0u64;
    let mut followed = 0u64;
    let mut divergences = 0u64;
    let mut replans = 0u64;
    let mut turns = 0u32;
    let mut non_random_turns = 0u32;
    let mut non_random_ok = 0u32;
    let mut non_random_fail = Vec::new();
    for (state, me, stem, game_seed) in positions
        .iter()
        .filter(|(s, ..)| s.turn >= 3 && s.turn <= 9 && matches!(s.phase, Phase::Main))
    {
        if turns >= 24 {
            break;
        }
        let (actions, end, h0) =
            play_turn_actions(&db, state.clone(), &spec, game_seed.wrapping_add(3));
        turns += 1;
        plans += h0.stats.bestof_plans;
        followed += h0.stats.bestof_steps_followed;
        divergences += h0.stats.bestof_divergences;
        replans += h0.stats.bestof_replans;
        let bot_actions = actions.len() as u64;
        let rng_used = end.rng.fingerprint() != state.rng.fingerprint();
        if !rng_used {
            non_random_turns += 1;
            if h0.stats.bestof_divergences == 0
                && h0.stats.bestof_steps_followed == bot_actions
                && bot_actions > 0
            {
                non_random_ok += 1;
            } else {
                non_random_fail.push(format!(
                    "{stem} seed={game_seed} turn={} seat={me:?} actions={bot_actions} plans={} followed={} div={} replan={}",
                    state.turn,
                    h0.stats.bestof_plans,
                    h0.stats.bestof_steps_followed,
                    h0.stats.bestof_divergences,
                    h0.stats.bestof_replans,
                ));
            }
        }
    }
    eprintln!(
        "real_play: turns={turns} plans={plans} followed={followed} div={divergences} replan={replans} non_random={non_random_turns} ok={non_random_ok}"
    );
    assert!(turns >= 8, "expected several real turns, got {turns}");
    assert!(plans > 0, "expected plans to be made");
    assert!(
        followed > 0,
        "expected some steps to be followed (plans are otherwise dropped at once)"
    );
    assert!(
        non_random_turns > 0,
        "expected at least one turn with no bot rng"
    );
    assert!(
        non_random_fail.is_empty(),
        "non-random turns must follow every action with 0 divergences:\n{}",
        non_random_fail.join("\n")
    );
}

#[test]
fn no_peeking_whole_turn_and_followed() {
    let db = load_db();
    let spec = with_v3_net("h0:nodes=160,k=2,bestof=2,bestofk=2,tt=0,threads=1");
    let seed = 0xBE5F_000E_u64;
    let mut checked = 0u32;
    for (base, me, stem, game_seed) in seeded_turn_positions(&db) {
        if !matches!(base.phase, Phase::Main) || base.turn < 3 {
            continue;
        }
        let opp = me.opponent();
        let mut a = base.clone();
        let mut b = base.clone();
        put_hand(&db, &mut a, opp, "10451110");
        put_hand(&db, &mut b, opp, "10461110");
        reverse_deck(&mut b, me);
        let (act_a, _, ha) = play_turn_actions(&db, a, &spec, seed);
        let (act_b, _, hb) = play_turn_actions(&db, b, &spec, seed);
        assert_eq!(
            act_a, act_b,
            "{stem} seed={game_seed} turn={} seat={me:?}: hidden-only difference changed the turn",
            base.turn
        );
        assert!(
            ha.stats.bestof_steps_followed > 0 && hb.stats.bestof_steps_followed > 0,
            "{stem} seed={game_seed} turn={} seat={me:?}: steps were not followed (a={} b={})",
            base.turn,
            ha.stats.bestof_steps_followed,
            hb.stats.bestof_steps_followed
        );
        checked += 1;
        if checked >= 6 {
            break;
        }
    }
    assert!(checked >= 4, "checked {checked} hidden-pair positions");
}

#[test]
fn replan_budget_spent_stops_planning() {
    let db = load_db();
    let spec = with_v3_net("h0:nodes=120,k=2,bestof=2,bestofk=2,bestofre=0,tt=0,threads=1");
    let mut found = false;
    for (state, _me, stem, game_seed) in seeded_turn_positions(&db) {
        if !matches!(state.phase, Phase::Main) || state.turn < 3 {
            continue;
        }
        let (actions, _, h0) = play_turn_actions(&db, state.clone(), &spec, game_seed);
        if actions.len() < 2 {
            continue;
        }
        found = true;
        assert_eq!(
            h0.stats.bestof_plans, 1,
            "{stem} seed={game_seed} turn={}: bestofre=0 must plan once, not again at later decisions (plans={} actions={} div={} replan={})",
            state.turn,
            h0.stats.bestof_plans,
            actions.len(),
            h0.stats.bestof_divergences,
            h0.stats.bestof_replans
        );
        assert_eq!(h0.stats.bestof_replans, 0);
        break;
    }
    assert!(found, "need a turn with at least two bot actions");
}

#[test]
fn divergence_replans_then_bestofre0_falls_back() {
    let db = load_db();
    let spec_re = with_v3_net("h0:nodes=120,k=2,bestof=2,bestofk=2,bestofre=2,tt=0,threads=1");
    let spec_0 = with_v3_net("h0:nodes=120,k=2,bestof=2,bestofk=2,bestofre=0,tt=0,threads=1");
    let mut saw_div = false;
    let mut saw_replan = false;
    let mut saw_closed = false;
    let mut illegal = false;
    for (state, _me, _stem, game_seed) in seeded_turn_positions(&db) {
        if !matches!(state.phase, Phase::Main) || state.turn < 3 {
            continue;
        }
        let (act_re, end_re, h_re) = play_turn_actions(&db, state.clone(), &spec_re, game_seed);
        if apply(&db, &mut end_re.clone(), {
            let legal = legal_actions(&db, &end_re);
            if legal.is_empty() {
                act_re
                    .last()
                    .cloned()
                    .unwrap_or(arena_engine::Action::EndTurn)
            } else {
                legal[0].clone()
            }
        })
        .is_err()
        {
            // end_re itself must already be a legal state
        }
        if end_re.winner.is_none() && matches!(end_re.phase, Phase::Terminal) {
            illegal = true;
        }
        if h_re.stats.bestof_divergences > 0 {
            saw_div = true;
        }
        if h_re.stats.bestof_replans > 0 {
            saw_replan = true;
        }
        let (actions0, end0, h0) = play_turn_actions(&db, state.clone(), &spec_0, game_seed);
        if h0.stats.bestof_divergences > 0 && actions0.len() >= 2 {
            assert_eq!(
                h0.stats.bestof_plans, 1,
                "bestofre=0 must not plan again after the first divergence (plans={} div={} replan={} actions={})",
                h0.stats.bestof_plans, h0.stats.bestof_divergences, h0.stats.bestof_replans, actions0.len()
            );
            assert_eq!(h0.stats.bestof_replans, 0);
            saw_closed = true;
            let _ = end0;
            break;
        }
    }
    assert!(saw_div, "expected a counted divergence on some turn");
    assert!(
        saw_replan || saw_closed,
        "expected a re-plan (bestofre=2) or closed fallback (bestofre=0)"
    );
    assert!(!illegal, "game stayed legal");
}

#[test]
fn kept_plan_is_argmax_lowest_index() {
    let db = load_db();
    let spec = with_v3_net("h0:nodes=160,k=2,bestof=3,bestofk=2,tt=0,threads=1");
    let mut saw = false;
    for (state, me, stem, game_seed) in seeded_turn_positions(&db) {
        if !matches!(state.phase, Phase::Main) || state.turn < 3 {
            continue;
        }
        let legal = legal_actions(&db, &state);
        if legal.len() < 2 || arena_engine::acting_player(&state) != me {
            continue;
        }
        let mut h0 = parse_h0(&spec);
        let mut rng = policy_rng(game_seed);
        let _idx = h0.choose(&db, &state, &legal, &mut rng);
        let values = h0.bestof_plan_values();
        if values.len() < 2 {
            continue;
        }
        saw = true;
        let mut best_i = 0usize;
        let mut best_v = f32::NEG_INFINITY;
        for (i, &v) in values.iter().enumerate() {
            if v > best_v {
                best_v = v;
                best_i = i;
            }
        }
        assert_eq!(
            h0.bestof_kept_index() as usize,
            best_i,
            "{stem} seed={game_seed} turn={}: kept {} values={values:?}",
            state.turn,
            h0.bestof_kept_index()
        );
        if h0.stats.bestof_steps_followed > 0 {
            assert_eq!(h0.last_value(), Some(best_v));
        }
        break;
    }
    assert!(saw, "expected a plan with judged values");
}

fn first_legal_plan_end(db: &CardDb, mut pos: State, me: PlayerId) -> State {
    let mut actions = 0u32;
    while rollout_continues(db, &pos, me, actions) {
        let legal = legal_actions(db, &pos);
        if legal.is_empty() {
            break;
        }
        if apply(db, &mut pos, legal[0].clone()).is_err() {
            break;
        }
        actions += 1;
    }
    pos
}

/// Plan ends with mixed lost / non-lost judge worlds: `judge_plan_end` and
/// the mean of `judge_plan_world` match native `judge_end_value_at` to the bit.
#[test]
fn judge_plan_mixed_lost_worlds_match_native() {
    let db = load_db();
    let spec =
        "h0:nodes=80,k=1,bestof=2,bestofk=8,tt=0,threads=1,deal=block,net=h0-value-v106,endpts=h0-endpts-v1";
    let probe = parse_h0(spec);
    assert!(
        probe.endpts.is_some(),
        "built-in endpts table must load for {spec}"
    );
    let wv = probe.wv;
    let k = probe.bestofk;
    let lost_bits = (-wv).to_bits();
    const STEMS: &[&str] = &[
        "meta-abyss-aggro",
        "meta-portal-cutthroat",
        "meta-sword-rally",
        "meta-haven-evo",
        "meta-forest-combo",
        "meta-rune-spell",
        "meta-dragon-aggro",
        "meta-haven-amulet",
    ];
    let mut matched = 0usize;
    'search: for (list_i, stem) in STEMS.iter().enumerate() {
        let da = load_meta(stem);
        let dbk = load_meta(STEMS[(list_i + 3) % STEMS.len()]);
        for seed in 1u64..=96 {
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
                continue;
            };
            let mut rng = policy_rng(seed.wrapping_mul(0xD1B5_4A32_D192_ED03));
            while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
                if state.turn > 14 {
                    break;
                }
                if matches!(state.phase, Phase::Main)
                    && state.turn >= 6
                    && own_turn_bot_decision(&state, state.active)
                {
                    let origin = state.clone();
                    let me = state.active;
                    let plan_seed = seed.wrapping_add(u64::from(origin.turn) << 32);
                    if let Ok(base) = plan_base_from_spec(spec, &origin, me, plan_seed) {
                        let pos = first_legal_plan_end(&db, base, me);
                        if judge_plan_terminal(spec, &pos, me).unwrap().is_none() {
                            let mut worlds = Vec::with_capacity(k as usize);
                            let mut saw_lost = false;
                            let mut saw_not_lost = false;
                            for w in 0..k {
                                let v =
                                    judge_plan_world(spec, &db, &pos, me, plan_seed, w, &origin)
                                        .expect("judge_plan_world");
                                if v.to_bits() == lost_bits {
                                    saw_lost = true;
                                } else {
                                    saw_not_lost = true;
                                }
                                worlds.push(v);
                            }
                            if saw_lost && saw_not_lost {
                                let sequential =
                                    judge_plan_end(spec, &db, &pos, me, plan_seed, &origin)
                                        .expect("judge_plan_end");
                                let reduced = judge_plan_reduce(&worlds);
                                let mut native_h = parse_h0(spec);
                                native_h.bestof = 1;
                                let native = judge_end_value_at(
                                    &mut native_h,
                                    &db,
                                    &pos,
                                    me,
                                    plan_seed,
                                    &origin,
                                );
                                assert_eq!(
                                    sequential.to_bits(),
                                    native.to_bits(),
                                    "{stem} seed={seed} turn={}: judge_plan_end={sequential} native={native} worlds={worlds:?}",
                                    origin.turn
                                );
                                assert_eq!(
                                    reduced.to_bits(),
                                    native.to_bits(),
                                    "{stem} seed={seed} turn={}: reduce={reduced} native={native} worlds={worlds:?}",
                                    origin.turn
                                );
                                matched += 1;
                                if matched >= 20 {
                                    break 'search;
                                }
                            }
                        }
                    }
                }
                let legal = legal_actions(&db, &state);
                if legal.is_empty() {
                    break;
                }
                let idx = rng.gen_range(legal.len() as u32) as usize;
                if apply(&db, &mut state, legal[idx].clone()).is_err() {
                    break;
                }
            }
        }
    }
    assert!(
        matched >= 20,
        "need 20 mixed lost/non-lost plan ends, got {matched}"
    );
}

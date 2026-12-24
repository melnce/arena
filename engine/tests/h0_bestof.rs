//! `bestof` whole-turn planning keys and behaviour.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use arena_engine::{
    apply, bot_plan_view_eq, bot_plan_view_key, determinize_block, follow_index, judge_deal_seed,
    judge_end_value_at, judge_plan_end, judge_plan_reduce, judge_plan_terminal, judge_plan_world,
    judge_world_seed, legal_actions, mix_seed, new_game, plan_base_from_spec,
    plan_seed_from_decision_seed, play_game_record, policy_rng, AnyPolicy, CardDb, CardId, First,
    GameConfig, H0Job, Phase, PlayerId, Policy, State, H0, JUDGE_DEAL_SEED_SALT, MAX_TURNS,
};
use serde_json::Value;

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

fn unknown_hand_n(state: &State, me: PlayerId) -> usize {
    let opp = me.opponent();
    let (_, additions) = state.player(opp).derive_public_knowledge();
    let mut add_left: BTreeMap<CardId, u32> = BTreeMap::new();
    for id in additions {
        *add_left.entry(id).or_insert(0) += 1;
    }
    state
        .player(opp)
        .hand
        .iter()
        .filter(|inst| {
            if inst.flags.was_fused {
                return false;
            }
            if let Some(n) = add_left.get_mut(&inst.card) {
                if *n > 0 {
                    *n -= 1;
                    return false;
                }
            }
            true
        })
        .count()
}

fn unknown_all_n(state: &State, me: PlayerId) -> usize {
    unknown_hand_n(state, me) + state.player(me.opponent()).deck.len()
}

fn opp_hand_key(state: &State, me: PlayerId) -> Vec<u32> {
    let mut ids: Vec<u32> = state
        .player(me.opponent())
        .hand
        .iter()
        .map(|c| c.id)
        .collect();
    ids.sort_unstable();
    ids
}

fn capture_json_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let base = repo_root().join("captures");
    if !base.is_dir() {
        return out;
    }
    if let Ok(months) = fs::read_dir(&base) {
        let mut months: Vec<_> = months.filter_map(|e| e.ok()).collect();
        months.sort_by_key(|e| e.file_name());
        for month in months {
            if !month.path().is_dir() {
                continue;
            }
            if let Ok(files) = fs::read_dir(month.path()) {
                let mut files: Vec<_> = files.filter_map(|e| e.ok()).collect();
                files.sort_by_key(|e| e.file_name());
                for f in files {
                    if f.path().extension().and_then(|s| s.to_str()) == Some("json") {
                        out.push(f.path());
                    }
                }
            }
        }
    }
    out
}

struct RecordedPos {
    label: String,
    state: State,
    seed: u64,
}

fn load_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("read")).expect("json")
}

fn capture_seed(cap: &Value) -> u64 {
    cap["seed"]
        .as_u64()
        .or_else(|| cap["seed"].as_str().and_then(|s| s.parse().ok()))
        .expect("seed")
}

fn recorded_hidden_positions(db: &CardDb, want: usize) -> Vec<RecordedPos> {
    let mut out = Vec::new();
    for path in capture_json_paths() {
        if out.len() >= want {
            break;
        }
        let cap = load_json(&path);
        let Ok(full) = replay_capture_to_ply(db, &cap, usize::MAX) else {
            continue;
        };
        let n = cap["actions"].as_array().map(|a| a.len()).unwrap_or(0);
        let mut last_turn = u32::MAX;
        let mut taken_this_file = false;
        for ply in 0..n {
            if out.len() >= want || taken_this_file {
                break;
            }
            let Ok(st) = replay_capture_to_ply(db, &cap, ply) else {
                continue;
            };
            if !matches!(st.phase, Phase::Main) || st.turn < 6 {
                continue;
            }
            if st.turn == last_turn {
                continue;
            }
            let me = st.active;
            if unknown_hand_n(&st, me) < 3 || unknown_all_n(&st, me) < 12 {
                continue;
            }
            if legal_actions(db, &st).len() < 2 {
                continue;
            }
            last_turn = st.turn;
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("cap");
            out.push(RecordedPos {
                label: format!("{stem}@ply{ply:04}/t{}", st.turn),
                state: st,
                seed: capture_seed(&cap) + ply as u64,
            });
            taken_this_file = true;
            let _ = &full;
        }
    }
    out
}

fn judge_spec() -> String {
    with_v3_net("h0:nodes=400,k=2,threads=1,tt=0,deal=block,bestof=2,bestofk=16")
}

fn pin_strong_spec() -> String {
    with_v3_net("h0:nodes=400,k=2,threads=1,tt=0,deal=block")
}

fn pin_max_spec() -> String {
    with_v3_net("h0:nodes=2000,k=4,threads=1,tt=0,deal=block,bestof=2,bestofk=16,oopen=3")
}

fn judge_hands(
    h: &H0,
    state: &State,
    me: PlayerId,
    plan_seed: u64,
    worlds: &[u32],
) -> Vec<Vec<u32>> {
    let block = h.deal == arena_engine::policy::Deal::Block && h.hread.is_none();
    let deal = judge_deal_seed(plan_seed);
    worlds
        .iter()
        .map(|&w| {
            let root = determinize_block(
                state,
                me,
                judge_world_seed(plan_seed, w),
                deal,
                w,
                h.info,
                None,
                block,
                None,
            );
            opp_hand_key(&root, me)
        })
        .collect()
}

/// First-action pins on 10 recorded hidden positions (`turn >= 6`, one per capture).
/// Strong has no `bestof` (must match parent). Max is the post-fix index.
/// Against the one-hand sabotage, 0 of these 10 Max first actions changed.
const DECISION_PINS: &[(&str, usize, usize)] = &[
    ("1063547098507149810-104cf827-w6dqdyngzp@ply0040/t6", 8, 5),
    ("10738062385506036508-5ce21003-szadmjusmw@ply0040/t6", 2, 2),
    ("10919757616131007080-5ce21003-qz9a9qb7ik@ply0046/t6", 3, 3),
    ("10948694022522588250-8795ded2-xtk2vdyyau@ply0038/t6", 5, 5),
    ("11030181580879783639-5ce21003-ky5v5807j1@ply0040/t6", 2, 2),
    ("11217091426694948306-97db9ba4-gbc917dyj5@ply0045/t6", 2, 8),
    ("11267827026531234656-5ce21003-3ve4xl9635@ply0043/t6", 1, 5),
    ("11462799888168798647-8795ded2-auih3reevx@ply0035/t6", 2, 2),
    ("11620224619124479943-104cf827-jaz9kfu0zc@ply0039/t6", 1, 1),
    ("11620224619124479943-5ce21003-53nnqzn2hk@ply0036/t6", 0, 0),
];

#[test]
fn judge_worlds_hold_distinct_dealt_hands() {
    let db = load_recorded_db();
    let cases = recorded_hidden_positions(&db, 10);
    assert!(
        cases.len() >= 10,
        "need 10 recorded positions with ≥3 unknown opp-hand cards and ≥12 unknown in all, got {}",
        cases.len()
    );
    let spec = judge_spec();
    let h = parse_h0(&spec);
    assert_eq!(h.bestofk, 16);
    assert_eq!(JUDGE_DEAL_SEED_SALT, 0x2000);
    let worlds: Vec<u32> = (0..16).collect();
    let zero: Vec<u32> = vec![0; 16];
    for case in &cases {
        assert!(
            unknown_hand_n(&case.state, case.state.active) >= 3,
            "{} unknown hand",
            case.label
        );
        assert!(
            unknown_all_n(&case.state, case.state.active) >= 12,
            "{} unknown all",
            case.label
        );
        let me = case.state.active;
        let plan_seed = plan_seed_from_decision_seed(case.seed);
        let hands = judge_hands(&h, &case.state, me, plan_seed, &worlds);
        let unique: BTreeSet<_> = hands.iter().cloned().collect();
        assert!(
            unique.len() >= 6,
            "{}: 16 judge worlds held {} distinct hands (need ≥6)",
            case.label,
            unique.len()
        );
        let sabotaged = judge_hands(&h, &case.state, me, plan_seed, &zero);
        let sab_unique: BTreeSet<_> = sabotaged.iter().cloned().collect();
        assert!(
            sab_unique.len() < 6,
            "{}: sabotage world=0 must fail the ≥6-hand check, got {}",
            case.label,
            sab_unique.len()
        );
    }
}

#[test]
fn both_plans_meet_the_same_judge_hands() {
    let db = load_recorded_db();
    let cases = recorded_hidden_positions(&db, 10);
    assert!(
        cases.len() >= 10,
        "need 10 recorded positions, got {}",
        cases.len()
    );
    let spec = judge_spec();
    let h = parse_h0(&spec);
    let worlds: Vec<u32> = (0..16).collect();
    for case in &cases {
        let me = case.state.active;
        let plan_seed = plan_seed_from_decision_seed(case.seed);
        let a = judge_hands(&h, &case.state, me, plan_seed, &worlds);
        let b = judge_hands(&h, &case.state, me, plan_seed, &worlds);
        assert_eq!(
            a, b,
            "{}: two plans of a turn must meet the same 16 hands",
            case.label
        );
        let base = plan_base_from_spec(&spec, &case.state, me, plan_seed).expect("plan_base");
        assert_eq!(
            opp_hand_key(&base, me),
            a[0],
            "{}: plan_deal_base is judge world 0",
            case.label
        );
        assert_eq!(
            mix_seed(plan_seed, JUDGE_DEAL_SEED_SALT),
            judge_deal_seed(plan_seed)
        );
    }
}

#[test]
fn judge_plan_world_matches_end_value_bits() {
    let db = load_recorded_db();
    let cases = recorded_hidden_positions(&db, 4);
    assert!(!cases.is_empty());
    let spec = judge_spec();
    let mut h = parse_h0(&spec);
    for case in &cases {
        let me = case.state.active;
        let plan_seed = plan_seed_from_decision_seed(case.seed);
        let sequential = judge_end_value_at(&mut h, &db, &case.state, me, plan_seed, &case.state);
        let mut worlds = Vec::new();
        for w in 0..h.bestofk {
            worlds.push(
                judge_plan_world(&spec, &db, &case.state, me, plan_seed, w, &case.state).unwrap(),
            );
        }
        assert_eq!(
            sequential.to_bits(),
            judge_plan_reduce(&worlds).to_bits(),
            "{} native vs per-world",
            case.label
        );
    }
}

#[test]
fn no_bestof_pins_match_parent_max_pins_update() {
    let db = load_recorded_db();
    let cases = recorded_hidden_positions(&db, 10);
    assert!(
        cases.len() >= 10,
        "need 10 recorded hidden positions, got {}",
        cases.len()
    );
    let strong = pin_strong_spec();
    let max = pin_max_spec();
    let mut max_changed = 0usize;
    let mut live: Vec<(&str, usize, usize)> = Vec::new();
    for case in &cases {
        let legal = legal_actions(&db, &case.state);
        let mut hs = parse_h0(&strong);
        let mut rng = policy_rng(case.seed);
        let si = hs.choose(&db, &case.state, &legal, &mut rng);
        assert_eq!(
            hs.stats.bestof_judge_calls, 0,
            "{}: specs without bestof must not judge plan worlds",
            case.label
        );
        let mut hold = parse_h0(&max);
        hold.bestof_one_hand = true;
        let mut rng = policy_rng(case.seed);
        let old_m = hold.choose(&db, &case.state, &legal, &mut rng);
        let mut hm = parse_h0(&max);
        let mut rng = policy_rng(case.seed);
        let mi = hm.choose(&db, &case.state, &legal, &mut rng);
        if mi != old_m {
            max_changed += 1;
        }
        eprintln!("    (\"{}\", {si}, {mi}), // one-hand {old_m}", case.label);
        live.push((case.label.as_str(), si, mi));
    }
    eprintln!("max decisions changed {max_changed}/{}", cases.len());
    assert_eq!(live.len(), DECISION_PINS.len());
    for ((label, si, mi), &(want_l, want_s, want_m)) in live.iter().zip(DECISION_PINS.iter()) {
        assert_eq!(*label, want_l, "recorded order drifted");
        assert_eq!(*si, want_s, "{label}: no-bestof decision changed");
        assert_eq!(*mi, want_m, "{label}: Max decision drifted");
    }
}

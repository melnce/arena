//! `bestof` whole-turn planning keys and behaviour.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use arena_engine::policy::Deal;
use arena_engine::{
    acting_player, apply, apply_neutral, bot_plan_view_eq, bot_plan_view_key, determinize_block,
    determinize_block_hand, judge_deal_seed, legal_actions, mix_seed, new_game, play_game_record,
    policy_rng, AnyPolicy, CardDb, CardId, First, GameConfig, H0Job, NeutralAction, Phase,
    PlayerId, Policy, State, H0, JUDGE_DEAL_SEED_SALT, MAX_TURNS,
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

fn follow_index(
    state: &State,
    me: PlayerId,
    legal: &[arena_engine::Action],
    view_key: u64,
    action: &arena_engine::Action,
) -> Option<usize> {
    if bot_plan_view_key(state, me) != view_key {
        return None;
    }
    legal.iter().position(|a| a == action)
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

fn deck_from_json(v: &Value) -> Vec<CardId> {
    let map = v.as_object().expect("deck object");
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

fn replay_to(db: &CardDb, cap: &Value, n: usize) -> Result<State, String> {
    let seed = cap["seed"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| cap["seed"].as_u64())
        .ok_or("seed")?;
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
    .map_err(|e| e.to_string())?;
    let actions = cap["actions"].as_array().ok_or("actions")?;
    for step in actions.iter().take(n) {
        if step.get("reseed").is_some() {
            st.reseed(step["reseed"].as_u64().expect("reseed"));
            continue;
        }
        let mut body = serde_json::Map::new();
        for (k, v) in step.as_object().ok_or("action object")? {
            if k == "value" || k == "bot_value" {
                continue;
            }
            body.insert(k.clone(), v.clone());
        }
        let neu: NeutralAction =
            serde_json::from_value(Value::Object(body)).map_err(|e| e.to_string())?;
        apply_neutral(db, &mut st, &neu).map_err(|e| e.to_string())?;
    }
    Ok(st)
}

fn action_player(step: &Value) -> Option<PlayerId> {
    if step.get("reseed").is_some() {
        return None;
    }
    let obj = step.as_object()?;
    for key in [
        "mulligan", "play", "attack", "evolve", "engage", "fuse", "bonus_pp", "choose", "confirm",
        "end_turn",
    ] {
        if let Some(inner) = obj.get(key).and_then(|v| v.as_object()) {
            if let Some(p) = inner.get("player").and_then(|v| v.as_str()) {
                return match p {
                    "a" | "A" => Some(PlayerId::A),
                    "b" | "B" => Some(PlayerId::B),
                    _ => continue,
                };
            }
        }
    }
    None
}

fn bot_seed_at_ply(cap: &Value, human: PlayerId, ply: usize) -> u64 {
    let bot = human.opponent();
    let base = cap["seed"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| cap["seed"].as_u64())
        .expect("seed");
    let actions = cap["actions"].as_array().expect("actions");
    let mut bot_seq = 0u64;
    for step in actions.iter().take(ply) {
        if let Some(who) = action_player(step) {
            if who == bot {
                bot_seq += 1;
            }
        }
    }
    base + bot_seq
}

fn human_side(cap: &Value) -> Option<PlayerId> {
    match cap.get("humanSide").and_then(|v| v.as_str()) {
        Some("a") | Some("A") => Some(PlayerId::A),
        Some("b") | Some("B") => Some(PlayerId::B),
        _ => None,
    }
}

struct CaptureBotTurn {
    game_id: String,
    turn: u32,
    start_ply: usize,
    human: PlayerId,
}

fn extract_bot_turns(db: &CardDb, cap: &Value) -> Vec<CaptureBotTurn> {
    let Some(human) = human_side(cap) else {
        return vec![];
    };
    if replay_to(db, cap, usize::MAX).is_err() {
        return vec![];
    }
    let bot = human.opponent();
    let actions = cap["actions"].as_array().expect("actions");
    let game_id = cap
        .get("game_id")
        .and_then(|v| v.as_str())
        .unwrap_or("?")
        .to_string();
    let mut slices = Vec::new();
    let mut current_plies: Vec<usize> = Vec::new();
    let mut turn_no = 0u32;

    for (ply, step) in actions.iter().enumerate() {
        let st = replay_to(db, cap, ply).expect("replay");
        if matches!(st.phase, Phase::Main) && acting_player(&st) == bot {
            if current_plies.is_empty() {
                turn_no += 1;
            }
            current_plies.push(ply);
        }
        if let Some(et) = step.get("end_turn") {
            if et.get("player").and_then(|v| v.as_str())
                == Some(if bot == PlayerId::A { "a" } else { "b" })
            {
                if let Some(&start_ply) = current_plies.first() {
                    slices.push(CaptureBotTurn {
                        game_id: game_id.clone(),
                        turn: turn_no,
                        start_ply,
                        human,
                    });
                }
                current_plies.clear();
            }
        }
    }
    slices
}

fn capture_paths(root: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let captures = root.join("captures");
    if captures.is_dir() {
        if let Ok(entries) = fs::read_dir(&captures) {
            for month in entries.flatten() {
                if month.path().is_dir() {
                    if let Ok(files) = fs::read_dir(month.path()) {
                        for f in files.flatten() {
                            let p = f.path();
                            if p.extension().is_some_and(|e| e == "json") {
                                paths.push(p);
                            }
                        }
                    }
                }
            }
        }
    }
    paths.sort();
    paths
}

/// Live vs `plan_deal_base` view keys at the first ply of a recorded bot turn.
#[test]
fn step0_view_key_matches_plan_base_on_known_failing_turns() {
    let db = load_recorded_db();
    let paths = capture_paths(&repo_root());
    if paths.is_empty() {
        eprintln!(
            "skip: no captures under {}/captures (fetch origin/captures)",
            repo_root().display()
        );
        return;
    }
    let wanted = [
        ("12851261533648277891-104cf827", 8u32),
        ("14373333400693579238-0febb02c", 8),
        ("11620224619124479943-104cf827", 4),
    ];
    for (gid, turn) in wanted {
        let cap = paths
            .iter()
            .find_map(|p| {
                let cap: Value = serde_json::from_str(&fs::read_to_string(p).ok()?).ok()?;
                let id = cap.get("game_id").and_then(|v| v.as_str())?;
                (id == gid).then_some(cap)
            })
            .unwrap_or_else(|| panic!("missing capture {gid}"));
        let t = extract_bot_turns(&db, &cap)
            .into_iter()
            .find(|t| t.turn == turn)
            .unwrap_or_else(|| panic!("missing {gid} t{turn}"));
        assert_eq!(t.game_id, gid);
        let st = replay_to(&db, &cap, t.start_ply).expect("replay");
        let bot = t.human.opponent();
        let seed = bot_seed_at_ply(&cap, t.human, t.start_ply);
        let plan_seed = policy_rng(seed).next_u64();
        let h = parse_h0(&with_v3_net("h0:deal=block"));
        let block = h.deal == Deal::Block && h.hread.is_none();
        let base = determinize_block_hand(
            &st,
            bot,
            plan_seed,
            judge_deal_seed(plan_seed),
            0,
            h.info,
            None,
            block,
            None,
            h.hand_deal(),
        );
        let live = bot_plan_view_key(&st, bot);
        let base_key = bot_plan_view_key(&base, bot);
        assert_eq!(
            live, base_key,
            "{gid} t{turn}: live view key {live:#x} != plan-base {base_key:#x}"
        );
    }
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

struct RecordedPos {
    label: String,
    state: State,
    seed: u64,
}

fn capture_seed(cap: &Value) -> u64 {
    cap["seed"]
        .as_u64()
        .or_else(|| cap["seed"].as_str().and_then(|s| s.parse().ok()))
        .expect("seed")
}

fn recorded_hidden_positions(db: &CardDb, want: usize) -> Vec<RecordedPos> {
    let mut out = Vec::new();
    for path in capture_paths(&repo_root()) {
        if out.len() >= want {
            break;
        }
        let cap: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("read")).expect("json");
        let n = cap["actions"].as_array().map(|a| a.len()).unwrap_or(0);
        let mut last_turn = u32::MAX;
        let mut taken_this_file = false;
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("cap");
        for ply in 0..n {
            if out.len() >= want || taken_this_file {
                break;
            }
            let Ok(st) = replay_to(db, &cap, ply) else {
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
            out.push(RecordedPos {
                label: format!("{stem}@ply{ply:04}/t{}", st.turn),
                state: st,
                seed: capture_seed(&cap) + ply as u64,
            });
            taken_this_file = true;
        }
    }
    out
}

fn judge_spec() -> String {
    with_v3_net("h0:nodes=400,k=2,threads=1,tt=0,deal=block,bestof=2,bestofk=16")
}

fn judge_opp_hands(h: &H0, state: &State, me: PlayerId, plan_seed: u64, k: u32) -> Vec<Vec<u32>> {
    let block = h.deal == Deal::Block && h.hread.is_none();
    (0..k)
        .map(|w| {
            let wseed = mix_seed(plan_seed, u64::from(w).wrapping_add(1));
            let (deal_seed, world) = if h.bestof_one_hand {
                (0, 0)
            } else {
                (judge_deal_seed(plan_seed), w)
            };
            let root = determinize_block_hand(
                state,
                me,
                wseed,
                deal_seed,
                world,
                h.info,
                None,
                block,
                None,
                h.hand_deal(),
            );
            opp_hand_key(&root, me)
        })
        .collect()
}

/// With `deal=block` and `bestofk=16`, judge worlds use distinct opponent hands;
/// `bestof_one_hand` restores the pre-fix single-hand deal.
#[test]
fn judge_worlds_hold_distinct_dealt_hands() {
    let db = load_recorded_db();
    let cases = recorded_hidden_positions(&db, 10);
    if cases.len() < 10 {
        eprintln!(
            "skip: need 10 recorded hidden positions, got {} (fetch captures)",
            cases.len()
        );
        return;
    }
    let spec = judge_spec();
    let h = parse_h0(&spec);
    assert_eq!(h.bestofk, 16);
    assert_eq!(JUDGE_DEAL_SEED_SALT, 0x2000);
    for case in &cases {
        assert!(
            unknown_hand_n(&case.state, case.state.active) >= 3,
            "{} unknown hand",
            case.label
        );
        let me = case.state.active;
        let plan_seed = policy_rng(case.seed).next_u64();
        let hands = judge_opp_hands(&h, &case.state, me, plan_seed, 16);
        let unique: BTreeSet<_> = hands.iter().cloned().collect();
        assert!(
            unique.len() >= 6,
            "{}: 16 judge worlds held {} distinct hands (need ≥6)",
            case.label,
            unique.len()
        );
        let mut sabotage = h.clone();
        sabotage.bestof_one_hand = true;
        let sab = judge_opp_hands(&sabotage, &case.state, me, plan_seed, 16);
        let sab_unique: BTreeSet<_> = sab.iter().cloned().collect();
        assert!(
            sab_unique.len() < 6,
            "{}: bestof_one_hand must collapse diversity, got {} distinct",
            case.label,
            sab_unique.len()
        );
        assert_eq!(
            mix_seed(plan_seed, JUDGE_DEAL_SEED_SALT),
            judge_deal_seed(plan_seed)
        );
    }
}

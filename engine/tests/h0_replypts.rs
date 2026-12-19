//! `replypts=`: measured points for the modelled opponent's finished turn.

use std::time::Instant;

use arena_engine::{
    acting_player, apply, endpts_phase, legal_actions, load_endpts, load_replypts, new_game,
    policy_rng, world, AnyPolicy, CardDb, CardId, First, GameConfig, H0Job, JobStep,
    KillDetOutcome, KillRollOutcome, PlayerId, Policy, PvEnd, WorldOutcome, H0,
};

mod common;
use common::*;

const CHEAP_OFF: &str = "h0:nodes=150,k=1,oopen=1,tt=0,info=all";
const DEC_OFF: &str = "h0:nodes=400,k=1,oopen=1,tt=0,info=all";
const FORMULA: &str = "h0:nodes=400,k=1,oopen=0,olethal=0,onext=0,tt=0,info=all";
const SEEDS: [u64; 6] = [11, 29, 47, 83, 101, 113];

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn meta_stems() -> Vec<String> {
    let text =
        std::fs::read_to_string(repo_root().join("oracle/decks/POOLS.json")).expect("POOLS.json");
    let pools: serde_json::Value = serde_json::from_str(&text).expect("pools json");
    pools["meta"]
        .as_array()
        .expect("meta pool")
        .iter()
        .map(|v| v.as_str().expect("stem").to_string())
        .collect()
}

fn load_meta(stem: &str) -> Vec<CardId> {
    load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")))
}

fn builtin_json() -> serde_json::Value {
    let path = repo_root().join("engine/models/h0-endpts-v1.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("endpts json")).expect("parse")
}

fn zero_weight_matrices(tbl: &mut serde_json::Value) {
    let n = tbl["terms"].as_array().expect("terms").len();
    let zeros: Vec<f64> = vec![0.0; n];
    let other = serde_json::json!([
        zeros.clone(),
        zeros.clone(),
        zeros.clone(),
        zeros.clone(),
        zeros.clone()
    ]);
    tbl["other"] = other.clone();
    if let Some(decks) = tbl["decks"].as_object_mut() {
        for entry in decks.values_mut() {
            entry["points"] = other.clone();
            if entry.get("against").is_some() {
                entry["against"] = other.clone();
            }
        }
    }
}

fn write_reply_table(tag: &str, static_w: [f64; 5], follower_w: Option<f64>) -> std::path::PathBuf {
    let mut tbl = builtin_json();
    if follower_w.is_some() {
        zero_weight_matrices(&mut tbl);
    }
    if let Some(w) = follower_w {
        let idx = tbl["terms"]
            .as_array()
            .expect("terms")
            .iter()
            .position(|t| {
                t.get("a").and_then(|a| a.as_str()) == Some("own followers")
                    && t.get("b").is_none()
                    && t.get("below").is_none()
            })
            .expect("own followers term");
        for p in 0..5 {
            tbl["other"][p][idx] = serde_json::json!(w);
        }
        if let Some(decks) = tbl["decks"].as_object_mut() {
            for entry in decks.values_mut() {
                for p in 0..5 {
                    entry["points"][p][idx] = serde_json::json!(w);
                }
            }
        }
    }
    tbl["mix"] = serde_json::json!({ "value": [0, 0, 0, 0, 0], "static": static_w });
    let path =
        std::env::temp_dir().join(format!("arena-replypts-{tag}-{}.json", std::process::id()));
    std::fs::write(&path, serde_json::to_vec(&tbl).expect("json")).expect("write");
    path
}

fn skip_mulligan(db: &CardDb, state: &mut arena_engine::State) {
    let mut rng = policy_rng(1);
    let mut builtin = parse_h0("h0:mull=rule");
    while matches!(state.phase, arena_engine::Phase::Mulligan { .. }) {
        let legal = legal_actions(db, state);
        if legal.is_empty() {
            break;
        }
        let idx = builtin.choose(db, state, &legal, &mut rng);
        apply(db, state, legal[idx].clone()).expect("mull");
    }
}

fn play_random_main_states(
    db: &CardDb,
    deck_a: &[CardId],
    deck_b: &[CardId],
    seed: u64,
    mut on_main: impl FnMut(&arena_engine::State, Option<(PlayerId, arena_engine::State)>),
) {
    let Ok(mut state) = new_game(
        db,
        GameConfig {
            seed,
            deck_a: deck_a.to_vec(),
            deck_b: deck_b.to_vec(),
            first: First::A,
            opening_hands: None,
        },
    ) else {
        return;
    };
    let mut rng = policy_rng(seed ^ 0x9e37);
    let mut nact = 0u32;
    while state.winner.is_none()
        && !matches!(state.phase, arena_engine::Phase::Terminal)
        && nact < 400
    {
        if matches!(state.phase, arena_engine::Phase::Main) {
            on_main(&state, None);
        }
        let legal = legal_actions(db, &state);
        if legal.is_empty() {
            break;
        }
        let idx = rng.gen_range(legal.len() as u32) as usize;
        let is_end = matches!(legal[idx], arena_engine::Action::EndTurn);
        let ender = if is_end {
            Some(acting_player(&state))
        } else {
            None
        };
        let before = if is_end { Some(state.clone()) } else { None };
        if apply(db, &mut state, legal[idx].clone()).is_err() {
            break;
        }
        if let (Some(me), Some(before)) = (ender, before) {
            if matches!(state.phase, arena_engine::Phase::Main) {
                on_main(&state, Some((me, before)));
            }
        }
        nact += 1;
        if state.turn > 16 {
            break;
        }
    }
}

fn is_won_or_lost(v: f32, wv: f32) -> bool {
    v == 1.0e9 || v == -1.0e9 || v == wv || v == -wv
}

fn clamp_open_wv(v: f32, wv: f32) -> f32 {
    let hi = wv.next_down();
    let lo = (-wv).next_up();
    v.clamp(lo, hi)
}

fn drive_job(spec: &str, db: &CardDb, st: &arena_engine::State, seed: u64) -> usize {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, .. } => return index as usize,
            JobStep::Kill { roll } => {
                if roll {
                    let out: KillRollOutcome =
                        arena_engine::kill_roll(db, st, spec, seed).expect("kill_roll");
                    step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
                } else {
                    let out: KillDetOutcome =
                        arena_engine::kill_det(db, st, spec, seed).expect("kill_det");
                    step = job.provide_kill_det(db, out).expect("provide_kill_det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Worlds { budgets } => {
                let mut outs = Vec::with_capacity(budgets.len());
                for (r, &b) in budgets.iter().enumerate() {
                    let wo: WorldOutcome = world(db, st, spec, seed, r, b).expect("world");
                    outs.push(wo);
                }
                step = job.finish(db, &outs).expect("finish");
            }
        }
    }
}

/// (a) Key off: 60 decisions match a second copy of the same spec (parent path).
#[test]
fn replypts_key_off_matches_parent() {
    let db = load_db();
    let stems = meta_stems();
    let mut n = 0u32;
    let mut si = 0usize;
    let mut seed = 7u64;
    while n < 60 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 3) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(19);
        let Ok(mut st) = new_game(
            &db,
            GameConfig {
                seed,
                deck_a: a,
                deck_b: b,
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        skip_mulligan(&db, &mut st);
        let mut nact = 0u32;
        while st.winner.is_none() && nact < 80 && n < 60 {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            if matches!(st.phase, arena_engine::Phase::Main) && legal.len() > 1 {
                let bot_seed = seed ^ 0x111 ^ nact as u64;
                let mut parent = parse_h0(DEC_OFF);
                let mut off = parse_h0(DEC_OFF);
                assert!(parent.replypts.is_none());
                assert!(off.replypts.is_none());
                let i0 = parent.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                let i1 = off.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                assert_eq!(i0, i1, "key-off action n={n}");
                match (parent.last_value, off.last_value) {
                    (Some(a), Some(b)) => {
                        assert!((a - b).abs() < 1e-6, "key-off value {a} vs {b} n={n}")
                    }
                    (None, None) => {}
                    other => panic!("key-off last_value {other:?} n={n}"),
                }
                n += 1;
            }
            let mut rng = policy_rng(seed ^ nact as u64);
            let i = rng.gen_range(legal.len() as u32) as usize;
            if apply(&db, &mut st, legal[i].clone()).is_err() {
                break;
            }
            nact += 1;
        }
        if seed > 80_000 {
            break;
        }
    }
    assert!(n >= 60, "too few decisions: {n}");
}

/// (b) `static=1` and all points 0: same decisions and values as without the key.
#[test]
fn replypts_identity_zero_points() {
    let db = load_db();
    let path = write_reply_table("id", [1.0; 5], Some(0.0));
    let on_spec = format!("{DEC_OFF},replypts={}", path.display());
    let stems = meta_stems();
    let mut compared = 0u32;
    let mut si = 0usize;
    let mut seed = 5u64;
    while compared < 40 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 2) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(11);
        let Ok(mut st) = new_game(
            &db,
            GameConfig {
                seed,
                deck_a: a,
                deck_b: b,
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        skip_mulligan(&db, &mut st);
        let mut nact = 0u32;
        while st.winner.is_none() && nact < 80 && compared < 40 {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            if matches!(st.phase, arena_engine::Phase::Main) && legal.len() > 1 {
                let bot_seed = seed ^ 0x222 ^ nact as u64;
                let mut off = parse_h0(DEC_OFF);
                let mut on = parse_h0(&on_spec);
                let i0 = off.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                let i1 = on.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                assert_eq!(i0, i1, "identity action n={compared}");
                match (off.last_value, on.last_value) {
                    (Some(a), Some(b)) => assert!(
                        (a - b).abs() < 1e-5,
                        "identity value {a} vs {b} n={compared}"
                    ),
                    (None, None) => {}
                    other => panic!("identity last_value {other:?}"),
                }
                compared += 1;
            }
            let mut rng = policy_rng(seed ^ nact as u64);
            let i = rng.gen_range(legal.len() as u32) as usize;
            if apply(&db, &mut st, legal[i].clone()).is_err() {
                break;
            }
            nact += 1;
        }
        if seed > 80_000 {
            break;
        }
    }
    let _ = std::fs::remove_file(&path);
    assert!(compared >= 40, "too few identity decisions: {compared}");
}

/// (c) On 100 states after an own turn, the wrapped value matches the formula
/// recomputed from the greedy reply's end state.
#[test]
fn replypts_formula_from_greedy_end() {
    let db = load_db();
    let static_w = [0.4, 0.5, 0.6, 0.7, 0.8];
    let path = write_reply_table("form", static_w, None);
    let spec = format!("{FORMULA},replypts={}", path.display());
    let table = load_replypts(&path.display().to_string()).expect("load replypts");
    let stems = meta_stems();
    let mut n = 0u32;
    let mut si = 0usize;
    let mut seed = 13u64;
    let mut searched_n = 0u32;
    while n < 100 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 4) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(23);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if n >= 100 {
                return;
            }
            if acting_player(st) == me || !matches!(st.phase, arena_engine::Phase::Main) {
                return;
            }
            let mut off = parse_h0(FORMULA);
            let mut on = parse_h0(&spec);
            let Some(end) = on.opponent_greedy_end(&db, st, me) else {
                return;
            };
            if acting_player(&end) != me {
                return;
            }
            off.reset_stats();
            on.reset_stats();
            let v = off.opponent_value(&db, st, me);
            let v_on = on.opponent_value(&db, st, me);
            if is_won_or_lost(v, off.wv)
                || is_won_or_lost(v_on, on.wv)
                || on.stats.opp_lethal_found > 0
            {
                return;
            }
            let opp = me.opponent();
            let q = endpts_phase(&end, opp) as usize;
            let pts = table.points(&db, &end, opp);
            let sw = static_w[q];
            let want = clamp_open_wv((sw * (v as f64) - pts) as f32, on.wv);
            assert!(
                (v_on - want).abs() < 1e-3,
                "formula {v_on} vs {want} v={v} pts={pts} q={q} n={n}"
            );
            n += 1;
        });
        if seed > 80_000 {
            break;
        }
    }
    // searched is recorded on lines that went through opponent_reply.
    {
        let a = load_meta("meta-rune-spell");
        let b = load_meta("meta-abyss-midrange");
        let mut seed = 41u64;
        while searched_n == 0 && seed < 120 {
            seed += 1;
            let Ok(mut st) = new_game(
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
            skip_mulligan(&db, &mut st);
            let mut nact = 0u32;
            while st.winner.is_none() && nact < 80 && searched_n == 0 {
                let legal = legal_actions(&db, &st);
                if legal.is_empty() {
                    break;
                }
                let me = acting_player(&st);
                if matches!(st.phase, arena_engine::Phase::Main)
                    && legal.len() > 1
                    && st.player(me).turns_taken >= 2
                {
                    let mut on = parse_h0(&format!("{DEC_OFF},replypts={}", path.display()));
                    on.arm_explain();
                    let _ = on.choose(&db, &st, &legal, &mut policy_rng(seed ^ nact as u64));
                    if let Some(rec) = on.take_explain() {
                        for c in rec.candidates.iter() {
                            for w in c.worlds.iter().filter(|w| !w.skipped) {
                                match w.end {
                                    Some(PvEnd::OppReply) | Some(PvEnd::OppOpen) => {
                                        assert!(
                                            w.searched.is_some(),
                                            "searched missing on {:?}",
                                            w.end
                                        );
                                        searched_n += 1;
                                    }
                                    Some(PvEnd::Tt) | Some(PvEnd::Static) => {
                                        assert!(w.searched.is_none(), "searched on {:?}", w.end);
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                let mut rng = policy_rng(seed ^ 0xabc ^ nact as u64);
                let i = rng.gen_range(legal.len() as u32) as usize;
                if apply(&db, &mut st, legal[i].clone()).is_err() {
                    break;
                }
                nact += 1;
            }
        }
    }
    let _ = std::fs::remove_file(&path);
    assert!(n >= 100, "too few formula states: {n}");
    assert!(
        searched_n > 0,
        "expected searched on opp_reply/opp_open worlds"
    );
}

/// (d) Opponent own-follower points change which opening line he picks.
#[test]
fn replypts_followers_change_opening() {
    let db = load_db();
    let path = write_reply_table("fol", [1.0; 5], Some(1000.0));
    let table = load_replypts(&path.display().to_string()).expect("load");
    let spec = format!("{CHEAP_OFF},olethal=0,replypts={}", path.display());
    let stems = meta_stems();
    let mut changed = 0u32;
    let mut looked = 0u32;
    for (si, seed) in SEEDS.iter().enumerate() {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 5) % stems.len()]);
        play_random_main_states(&db, &a, &b, *seed, |st, after| {
            let Some((me, _)) = after else { return };
            if acting_player(st) == me || !matches!(st.phase, arena_engine::Phase::Main) {
                return;
            }
            let h = parse_h0(&spec);
            let legal = legal_actions(&db, st);
            if legal.len() < 2 {
                return;
            }
            let opp = me.opponent();
            let mut best_off: Option<(f32, usize)> = None;
            let mut best_on: Option<(f32, usize)> = None;
            for (i, a) in legal.iter().enumerate() {
                let mut s = st.clone();
                if apply(&db, &mut s, a.clone()).is_err() {
                    continue;
                }
                let Some(end) = h.opponent_greedy_end(&db, &s, me) else {
                    continue;
                };
                if acting_player(&end) != me {
                    continue;
                }
                let v = h.evaluate(&db, &end, me);
                if is_won_or_lost(v, h.wv) {
                    continue;
                }
                let pts = table.points(&db, &end, opp);
                let wrapped = clamp_open_wv(((v as f64) - pts) as f32, h.wv);
                best_off = Some(match best_off {
                    None => (v, i),
                    Some((bv, bi)) if v < bv - 1e-5 || ((v - bv).abs() <= 1e-5 && i < bi) => (v, i),
                    Some(prev) => prev,
                });
                best_on = Some(match best_on {
                    None => (wrapped, i),
                    Some((bv, bi))
                        if wrapped < bv - 1e-5 || ((wrapped - bv).abs() <= 1e-5 && i < bi) =>
                    {
                        (wrapped, i)
                    }
                    Some(prev) => prev,
                });
            }
            if let (Some((_, io)), Some((_, in_))) = (best_off, best_on) {
                looked += 1;
                if io != in_ {
                    changed += 1;
                }
            }
        });
    }
    let _ = std::fs::remove_file(&path);
    eprintln!("replypts opening pick: looked={looked} changed={changed}");
    assert!(looked >= 8, "too few opening comparisons: {looked}");
    assert!(
        changed >= 1,
        "follower table did not change any opening pick"
    );
}

/// (e) Lethal for the opponent still returns the lost value; a cap-cut reply
/// keeps the plain value.
#[test]
fn replypts_lethal_and_cap() {
    let db = load_db();
    let path = write_reply_table("cap", [0.8; 5], Some(50.0));
    let on_spec = format!("{CHEAP_OFF},replypts={}", path.display());
    let stems = meta_stems();
    let mut n_lethal = 0u32;
    let mut n_cap = 0u32;
    let mut si = 0usize;
    let mut seed = 17u64;
    while (n_lethal < 3 || n_cap < 3) && seed < 80_000 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 6) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(29);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if acting_player(st) == me || !matches!(st.phase, arena_engine::Phase::Main) {
                return;
            }
            if n_lethal < 8 {
                let mut off = parse_h0(CHEAP_OFF);
                let mut on = parse_h0(&on_spec);
                off.reset_stats();
                on.reset_stats();
                let v_off = off.opponent_value(&db, st, me);
                let v_on = on.opponent_value(&db, st, me);
                if off.stats.opp_lethal_found > 0 || on.stats.opp_lethal_found > 0 {
                    assert_eq!(v_on, -on.wv, "lethal must stay lost");
                    assert_eq!(v_off, v_on);
                    n_lethal += 1;
                }
            }
            if n_cap < 8 {
                let mut off = parse_h0("h0:nodes=4,k=1,oopen=0,olethal=0,onext=0,tt=0,info=all");
                let mut on = parse_h0(&format!(
                    "h0:nodes=4,k=1,oopen=0,olethal=0,onext=0,tt=0,info=all,replypts={}",
                    path.display()
                ));
                off.reset_stats();
                on.reset_stats();
                let v_off = off.opponent_value(&db, st, me);
                let v_on = on.opponent_value(&db, st, me);
                let unfinished = on.opponent_greedy_end(&db, st, me).is_none();
                if unfinished || on.stats.opp_cap_hits > 0 {
                    assert!(
                        (v_on - v_off).abs() < 1e-5,
                        "cap-cut {v_on} vs plain {v_off}"
                    );
                    n_cap += 1;
                }
            }
        });
    }
    let _ = std::fs::remove_file(&path);
    eprintln!("replypts lethal/cap: lethal={n_lethal} cap={n_cap}");
    assert!(n_lethal >= 1, "no lethal samples");
    assert!(n_cap >= 1, "no cap-cut samples");
}

/// (f) `points(s, opp)` from replypts equals `endpts` points when the opponent is the bot.
#[test]
fn replypts_points_antisymmetric() {
    let db = load_db();
    let path = write_reply_table("anti", [1.0; 5], None);
    let reply = load_replypts(&path.display().to_string()).expect("reply");
    let endpts = load_endpts(&path.display().to_string()).expect("endpts");
    let a = load_meta("meta-sword-rally");
    let b = load_meta("meta-rune-spell");
    let mut n = 0u32;
    play_random_main_states(&db, &a, &b, 42, |st, _| {
        if n >= 50 {
            return;
        }
        if !matches!(st.phase, arena_engine::Phase::Main) {
            return;
        }
        let me = acting_player(st);
        let opp = me.opponent();
        let from_reply = reply.points(&db, st, opp);
        let from_endpts = endpts.points(&db, st, opp);
        assert!(
            (from_reply - from_endpts).abs() < 1e-12,
            "points(s, opp) {from_reply} vs endpts-as-opp {from_endpts}"
        );
        n += 1;
    });
    let _ = std::fs::remove_file(&path);
    assert!(n >= 50, "too few antisymmetry states: {n}");
}

/// (g) `mix.value` other than 0 in the file is refused.
#[test]
fn replypts_refuses_nonzero_mix_value() {
    let mut tbl = builtin_json();
    tbl["mix"] = serde_json::json!({
        "value": [0.0, 0.0, 0.1, 0.0, 0.0],
        "static": [1, 1, 1, 1, 1]
    });
    let path = std::env::temp_dir().join(format!("arena-replypts-bad-{}.json", std::process::id()));
    std::fs::write(&path, serde_json::to_vec(&tbl).unwrap()).unwrap();
    let e = AnyPolicy::parse_spec(&format!("h0:replypts={}", path.display())).unwrap_err();
    assert!(
        e.contains("replypts requires mix with value 0 in all five phases"),
        "{e}"
    );
    let e = load_replypts(&path.display().to_string()).unwrap_err();
    assert!(e.contains("value 0 in all five phases"), "{e}");
    let _ = std::fs::remove_file(&path);

    let e = AnyPolicy::parse_spec("h0:replypts=h0-endpts-v1").unwrap_err();
    assert!(
        e.contains("replypts requires mix with value 0 in all five phases"),
        "{e}"
    );
    let e = AnyPolicy::parse_spec("h0:value=v0,replypts=h0-endpts-v1").unwrap_err();
    assert!(e.contains("replypts requires net="), "{e}");
}

#[test]
fn replypts_spec_round_trips() {
    let path = write_reply_table("spec", [1.0; 5], None);
    let spec = format!("h0:nodes=80,replypts={}", path.display());
    let parsed = AnyPolicy::parse_spec(&spec).unwrap_or_else(|e| panic!("{e}"));
    assert!(parsed.spec().contains("replypts="), "{}", parsed.spec());
    let again = AnyPolicy::parse_spec(&parsed.spec()).unwrap();
    assert_eq!(again, parsed);
    let off = AnyPolicy::parse_spec("h0").unwrap();
    assert!(!off.spec().contains("replypts"));
    let both = format!("h0:endpts=h0-endpts-v1,replypts={}", path.display());
    let p = AnyPolicy::parse_spec(&both).unwrap();
    assert!(p.spec().contains("endpts="));
    assert!(p.spec().contains("replypts="));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn replypts_jobs_match_native() {
    let db = load_db();
    let path = write_reply_table("job", [1.0; 5], None);
    let spec = format!("{CHEAP_OFF},replypts={}", path.display());
    let a = load_meta("meta-rune-spell");
    let b = load_meta("meta-abyss-midrange");
    let mut n = 0u32;
    let seed = 29u64;
    let Ok(mut st) = new_game(
        &db,
        GameConfig {
            seed,
            deck_a: a,
            deck_b: b,
            first: First::A,
            opening_hands: None,
        },
    ) else {
        panic!("new_game");
    };
    skip_mulligan(&db, &mut st);
    let mut nact = 0u32;
    while st.winner.is_none() && nact < 80 && n < 8 {
        let legal = legal_actions(&db, &st);
        if legal.is_empty() {
            break;
        }
        if matches!(st.phase, arena_engine::Phase::Main) && legal.len() > 1 {
            let bot_seed = seed ^ 0x5a5a ^ nact as u64;
            let mut native = parse_h0(&spec);
            let idx = native.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
            let job_idx = drive_job(&spec, &db, &st, bot_seed);
            assert_eq!(idx, job_idx, "job vs native n={n}");
            n += 1;
        }
        let mut rng = policy_rng(seed ^ nact as u64);
        let i = rng.gen_range(legal.len() as u32) as usize;
        if apply(&db, &mut st, legal[i].clone()).is_err() {
            break;
        }
        nact += 1;
    }
    let _ = std::fs::remove_file(&path);
    assert!(n >= 4, "too few job decisions: {n}");
}

/// (h) Time per decision with and without the key on 40 middle-game decisions.
#[test]
fn replypts_timing() {
    let db = load_db();
    let path = write_reply_table("time", [0.5; 5], None);
    let off_spec = "h0:nodes=8000,k=2,oopen=1,tt=0,info=all";
    let on_spec = format!("{off_spec},replypts={}", path.display());
    let a = load_meta("meta-sword-rally");
    let b = load_meta("meta-rune-spell");
    let mut states = Vec::new();
    let mut seed = 61u64;
    while states.len() < 40 && seed < 400 {
        seed += 1;
        let Ok(mut st) = new_game(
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
        skip_mulligan(&db, &mut st);
        let mut nact = 0u32;
        while st.winner.is_none() && nact < 120 && states.len() < 40 {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            let me = acting_player(&st);
            if matches!(st.phase, arena_engine::Phase::Main)
                && legal.len() > 1
                && st.player(me).turns_taken >= 3
                && st.turn >= 6
            {
                states.push(st.clone());
            }
            let mut rng = policy_rng(seed ^ nact as u64);
            let i = rng.gen_range(legal.len() as u32) as usize;
            if apply(&db, &mut st, legal[i].clone()).is_err() {
                break;
            }
            nact += 1;
        }
    }
    assert_eq!(states.len(), 40);
    let run = |spec: &str| -> f64 {
        let mut ms = 0.0;
        for (i, st) in states.iter().enumerate() {
            let legal = legal_actions(&db, st);
            let mut h = parse_h0(spec);
            let t0 = Instant::now();
            let _ = h.choose(&db, st, &legal, &mut policy_rng(2000 + i as u64));
            ms += t0.elapsed().as_secs_f64() * 1000.0;
        }
        ms / states.len() as f64
    };
    let off_ms = run(off_spec);
    let on_ms = run(&on_spec);
    let _ = std::fs::remove_file(&path);
    eprintln!(
        "replypts timing (n=40, nodes=8000,k=2): off={off_ms:.1} ms/dec on={on_ms:.1} ms/dec"
    );
}

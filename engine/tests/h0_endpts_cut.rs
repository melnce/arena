//! Optional `mix.cut`: below `s − cut` the searched value counts fully.

use arena_engine::{
    acting_player, apply, endpts_phase, legal_actions, load_endpts, mix_combine, new_game,
    policy_rng, Action, AnyPolicy, CardDb, CardId, EndptsTable, First, GameConfig, Phase, PlayerId,
    Policy, H0,
};

mod common;
use common::*;

const CHEAP_OFF: &str = "h0:nodes=150,k=1,oopen=1,tt=0,info=all";
const DEC_OFF: &str = "h0:nodes=400,k=1,oopen=1,tt=0,info=all";
const SEEDS: [u64; 4] = [11, 29, 47, 83];
const MIX_VALUE: [f64; 5] = [0.70, 0.55, 0.40, 0.25, 0.10];
const MIX_STATIC: [f64; 5] = [0.20, 0.35, 0.50, 0.65, 0.80];
const CUT_VALUE: [f64; 5] = [0.25; 5];
const CUT_ALL: [f64; 5] = [10.0; 5];
const CUT_WIDE: [f64; 5] = [1000.0; 5];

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

fn no_mix_json() -> serde_json::Value {
    let path = repo_root().join("engine/tests/fixtures/endpts-no-mix.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("no-mix json")).expect("parse")
}

fn write_mix_table(
    tag: &str,
    value: [f64; 5],
    static_w: [f64; 5],
    cut: Option<serde_json::Value>,
) -> std::path::PathBuf {
    let mut tbl = no_mix_json();
    let mut mix = serde_json::json!({ "value": value, "static": static_w });
    if let Some(c) = cut {
        mix["cut"] = c;
    }
    tbl["mix"] = mix;
    let path = std::env::temp_dir().join(format!(
        "arena-endpts-cut-{tag}-{}.json",
        std::process::id()
    ));
    std::fs::write(&path, serde_json::to_vec(&tbl).expect("mix json")).expect("write mix");
    path
}

fn cheap_spec(path: &std::path::Path) -> String {
    format!("{CHEAP_OFF},endpts={}", path.display())
}

fn dec_spec(path: &std::path::Path) -> String {
    format!("{DEC_OFF},endpts={}", path.display())
}

fn clamp_open_wv_ref(v: f32, wv: f32) -> f32 {
    let hi = wv.next_down();
    let lo = (-wv).next_up();
    v.clamp(lo, hi)
}

fn is_won_or_lost(v: f32, wv: f32) -> bool {
    v == 1.0e9 || v == -1.0e9 || v == wv || v == -wv
}

fn skip_mulligan(db: &CardDb, state: &mut arena_engine::State) {
    let mut rng = policy_rng(1);
    let mut builtin = parse_h0("h0:mull=rule");
    while matches!(state.phase, Phase::Mulligan { .. }) {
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
    while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) && nact < 400 {
        if matches!(state.phase, Phase::Main) {
            on_main(&state, None);
        }
        let legal = legal_actions(db, &state);
        if legal.is_empty() {
            break;
        }
        let idx = rng.gen_range(legal.len() as u32) as usize;
        let is_end = matches!(legal[idx], Action::EndTurn);
        let ender = if is_end {
            Some(acting_player(&state))
        } else {
            None
        };
        let before = if is_end { Some(state.clone()) } else { None };
        if apply(db, &mut state, legal[idx].clone()).is_err() {
            break;
        }
        if let (Some(me), Some(_before)) = (ender, before) {
            if matches!(state.phase, Phase::Main) {
                on_main(&state, Some((me, _before)));
            }
        }
        nact += 1;
        if state.turn > 16 {
            break;
        }
    }
}

fn collect_decisions(db: &CardDb, n: u32) -> Vec<(arena_engine::State, u64)> {
    let stems = meta_stems();
    let mut out = Vec::new();
    for (si, stem) in stems.iter().enumerate() {
        if out.len() >= n as usize {
            break;
        }
        let meta = load_meta(stem);
        let opp = load_meta(&stems[(si + 7) % stems.len()]);
        for meta_second in [false, true] {
            if out.len() >= n as usize {
                break;
            }
            let (deck_a, deck_b, me) = if meta_second {
                (opp.as_slice(), meta.as_slice(), PlayerId::B)
            } else {
                (meta.as_slice(), opp.as_slice(), PlayerId::A)
            };
            for &seed in &SEEDS {
                if out.len() >= n as usize {
                    break;
                }
                let Ok(mut st) = new_game(
                    db,
                    GameConfig {
                        seed,
                        deck_a: deck_a.to_vec(),
                        deck_b: deck_b.to_vec(),
                        first: First::A,
                        opening_hands: None,
                    },
                ) else {
                    continue;
                };
                skip_mulligan(db, &mut st);
                let mut nact = 0u32;
                while st.winner.is_none() && nact < 200 && out.len() < n as usize {
                    if st.player(me).turns_taken > 8 && st.active != me {
                        break;
                    }
                    let legal = legal_actions(db, &st);
                    if legal.is_empty() {
                        break;
                    }
                    let bot_turn = acting_player(&st) == me
                        && matches!(st.phase, Phase::Main)
                        && st.player(me).turns_taken >= 1
                        && st.player(me).turns_taken <= 8;
                    if bot_turn && legal.len() > 1 {
                        out.push((st.clone(), seed ^ 0xC0FFEE ^ nact as u64));
                    }
                    let idx = {
                        let mut rng = policy_rng(seed ^ 0x111 ^ nact as u64);
                        rng.gen_range(legal.len() as u32) as usize
                    };
                    if apply(db, &mut st, legal[idx].clone()).is_err() {
                        break;
                    }
                    nact += 1;
                }
            }
        }
    }
    out
}

fn choose_pair(
    db: &CardDb,
    st: &arena_engine::State,
    spec_a: &str,
    spec_b: &str,
    seed: u64,
) -> (usize, usize, Option<f32>, Option<f32>) {
    let legal = legal_actions(db, st);
    let mut a = parse_h0(spec_a);
    let mut b = parse_h0(spec_b);
    let ia = a.choose(db, st, &legal, &mut policy_rng(seed));
    let ib = b.choose(db, st, &legal, &mut policy_rng(seed));
    (ia, ib, a.last_value, b.last_value)
}

/// (a) Tables without `cut`: 60 decisions identical to a no-cut mix (parent formula).
#[test]
fn endpts_cut_absent_matches_parent() {
    let db = load_db();
    let nocut = write_mix_table("a0", MIX_VALUE, MIX_STATIC, None);
    let nulls = write_mix_table(
        "a1",
        MIX_VALUE,
        MIX_STATIC,
        Some(serde_json::json!([null, null, null, null, null])),
    );
    let spec_a = dec_spec(&nocut);
    let spec_b = dec_spec(&nulls);
    let states = collect_decisions(&db, 60);
    assert!(states.len() >= 60, "too few decisions: {}", states.len());
    let mut mismatch = 0u32;
    for (st, seed) in states.iter().take(60) {
        let (ia, ib, va, vb) = choose_pair(&db, st, &spec_a, &spec_b, *seed);
        if ia != ib || va != vb {
            mismatch += 1;
        }
    }
    let _ = std::fs::remove_file(&nulls);
    assert_eq!(mismatch, 0, "no-cut vs null-cut mismatch {mismatch}/60");

    let spec = cheap_spec(&nocut);
    let table = load_endpts(&nocut.display().to_string()).expect("load");
    let stems = meta_stems();
    let mut n = 0u32;
    let mut si = 0usize;
    let mut seed = 7u64;
    while n < 60 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 3) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(31);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if n >= 60 || acting_player(st) == me || !matches!(st.phase, Phase::Main) {
                return;
            }
            let mut off = parse_h0(CHEAP_OFF);
            let mut on = parse_h0(&spec);
            let v_off = off.opponent_value(&db, st, me);
            let v_on = on.opponent_value(&db, st, me);
            if is_won_or_lost(v_off, off.wv) {
                assert!((v_on - v_off).abs() < 1e-6);
                n += 1;
                return;
            }
            let pts = table.points(&db, st, me);
            let phase = endpts_phase(st, me) as usize;
            let s = -(off.evaluate(&db, st, me.opponent()) as f64);
            let want = mix_combine(
                (MIX_VALUE[phase], MIX_STATIC[phase]),
                None,
                v_off as f64,
                s,
                pts,
                0.0,
                0.0,
            );
            if want.abs() >= f64::from(off.wv) - 1e-2 {
                return;
            }
            let want_c = clamp_open_wv_ref(want as f32, off.wv);
            assert!(
                (v_on - want_c).abs() < 1e-3,
                "parent mix {v_on} vs {want_c} n={n}"
            );
            n += 1;
        });
        if seed > 80_000 {
            break;
        }
    }
    let _ = std::fs::remove_file(&nocut);
    assert_eq!(n, 60, "collected {n} parent-formula states");
}

/// (b) `cut` of 1000 everywhere: identical to no cut.
#[test]
fn endpts_cut_1000_matches_no_cut() {
    let db = load_db();
    let nocut = write_mix_table("b0", MIX_VALUE, MIX_STATIC, None);
    let wide = write_mix_table(
        "b1",
        MIX_VALUE,
        MIX_STATIC,
        Some(serde_json::json!(CUT_WIDE)),
    );
    let spec_a = dec_spec(&nocut);
    let spec_b = dec_spec(&wide);
    let states = collect_decisions(&db, 60);
    assert!(states.len() >= 60, "too few decisions: {}", states.len());
    let mut mismatch = 0u32;
    for (st, seed) in states.iter().take(60) {
        let (ia, ib, va, vb) = choose_pair(&db, st, &spec_a, &spec_b, *seed);
        if ia != ib {
            mismatch += 1;
        }
        match (va, vb) {
            (Some(x), Some(y)) if (x - y).abs() > 1e-5 => mismatch += 1,
            (None, None) => {}
            (Some(_), Some(_)) => {}
            _ => mismatch += 1,
        }
    }
    let _ = std::fs::remove_file(&nocut);
    let _ = std::fs::remove_file(&wide);
    assert_eq!(mismatch, 0, "cut=1000 vs no cut mismatch {mismatch}/60");
}

/// (c) 200 after-own-turn states: `opponent_value` matches the cut formula;
/// at least 20 lie below the cut.
#[test]
fn endpts_cut_opponent_value_formula() {
    let db = load_db();
    let stems = meta_stems();
    let path = write_mix_table(
        "c1",
        CUT_VALUE,
        MIX_STATIC,
        Some(serde_json::json!(CUT_ALL)),
    );
    let table = load_endpts(&path.display().to_string()).expect("load cut table");
    let spec = cheap_spec(&path);
    let mut n = 0u32;
    let mut below = 0u32;
    let mut si = 0usize;
    let mut seed = 7u64;
    while n < 200 || below < 20 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 3) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(31);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if !matches!(st.phase, Phase::Main) {
                return;
            }
            if acting_player(st) == me {
                return;
            }
            let mut off = parse_h0(CHEAP_OFF);
            let mut on = parse_h0(&spec);
            let v_off = off.opponent_value(&db, st, me);
            let v_on = on.opponent_value(&db, st, me);
            if is_won_or_lost(v_off, off.wv) {
                if n < 200 {
                    assert!(
                        (v_on - v_off).abs() < 1e-6,
                        "terminal must stay plain: off={v_off} on={v_on}"
                    );
                    n += 1;
                }
                return;
            }
            let pts = table.points(&db, st, me);
            let phase = endpts_phase(st, me) as usize;
            let s = -(off.evaluate(&db, st, me.opponent()) as f64);
            let v = v_off as f64;
            if v < s - CUT_ALL[phase] && below < 10_000 {
                below += 1;
            }
            if n >= 200 {
                return;
            }
            let want = mix_combine(
                (CUT_VALUE[phase], MIX_STATIC[phase]),
                Some(CUT_ALL[phase]),
                v,
                s,
                pts,
                0.0,
                0.0,
            );
            if want.abs() >= f64::from(off.wv) - 1e-2 {
                assert!(
                    v_on.abs() < off.wv && !is_won_or_lost(v_on, off.wv),
                    "clamped value must stay strictly inside ±wv: on={v_on}"
                );
            } else {
                let want_c = clamp_open_wv_ref(want as f32, off.wv);
                assert!(
                    (v_on - want_c).abs() < 1e-3,
                    "cut mix {v_on} vs {want_c} off={v_off} s={s} pts={pts} p={phase} n={n}"
                );
                n += 1;
            }
        });
        if seed > 200_000 {
            break;
        }
    }
    let _ = std::fs::remove_file(&path);
    assert_eq!(n, 200, "collected {n} after-own-turn states");
    assert!(below >= 20, "only {below} states below the cut");
    eprintln!("cut opponent_value: {n} states, {below} below cut");
}

/// (d) `value[p] == 0` with a cut computes the reply; without a cut it does not.
#[test]
fn endpts_cut_blocks_mix_zero_skip() {
    let db = load_db();
    let stems = meta_stems();
    let skip_path = write_mix_table("d0", [0.0; 5], MIX_STATIC, None);
    let cut_path = write_mix_table("d1", [0.0; 5], MIX_STATIC, Some(serde_json::json!(CUT_ALL)));
    let skip_spec = format!("{CHEAP_OFF},olethal=0,endpts={}", skip_path.display());
    let cut_spec = format!("{CHEAP_OFF},olethal=0,endpts={}", cut_path.display());
    let mut n_skip = 0u32;
    let mut n_cut = 0u32;
    let mut si = 0usize;
    let mut seed = 9u64;
    while n_skip < 20 || n_cut < 20 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 5) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(17);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if acting_player(st) == me || !matches!(st.phase, Phase::Main) {
                return;
            }
            if n_skip < 20 {
                let mut skip = parse_h0(&skip_spec);
                skip.reset_stats();
                let _ = skip.opponent_value(&db, st, me);
                assert_eq!(skip.stats.endpts_static_leaves, 1);
                assert_eq!(skip.stats.opp_leaves, 0);
                n_skip += 1;
            }
            if n_cut < 20 {
                let mut on = parse_h0(&cut_spec);
                on.reset_stats();
                let _ = on.opponent_value(&db, st, me);
                assert_eq!(
                    on.stats.endpts_static_leaves, 0,
                    "cut must not skip the modelled reply"
                );
                assert!(
                    on.stats.opp_leaves >= 1,
                    "cut must run the reply (opp_leaves={})",
                    on.stats.opp_leaves
                );
                n_cut += 1;
            }
        });
        if seed > 80_000 {
            break;
        }
    }
    let _ = std::fs::remove_file(&skip_path);
    let _ = std::fs::remove_file(&cut_path);
    assert!(n_skip >= 20, "too few skip states: {n_skip}");
    assert!(n_cut >= 20, "too few cut states: {n_cut}");
}

/// (e) Phases with `null` behave as without a cut.
#[test]
fn endpts_cut_null_phase_matches_no_cut() {
    let db = load_db();
    let stems = meta_stems();
    let nocut = write_mix_table("e0", MIX_VALUE, MIX_STATIC, None);
    let mixed = write_mix_table(
        "e1",
        MIX_VALUE,
        MIX_STATIC,
        Some(serde_json::json!([10.0, null, 10.0, null, 10.0])),
    );
    let spec_off = cheap_spec(&nocut);
    let spec_on = cheap_spec(&mixed);
    let mut n_null = 0u32;
    let mut n_cut = 0u32;
    let mut si = 0usize;
    let mut seed = 11u64;
    while n_null < 20 || n_cut < 20 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 2) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(19);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if acting_player(st) == me || !matches!(st.phase, Phase::Main) {
                return;
            }
            let phase = endpts_phase(st, me) as usize;
            let mut a = parse_h0(&spec_off);
            let mut b = parse_h0(&spec_on);
            let va = a.opponent_value(&db, st, me);
            let vb = b.opponent_value(&db, st, me);
            if phase == 1 || phase == 3 {
                if n_null >= 20 {
                    return;
                }
                assert!((va - vb).abs() < 1e-5, "null phase {phase}: {va} vs {vb}");
                n_null += 1;
            } else if n_cut < 20 {
                n_cut += 1;
            }
        });
        if seed > 80_000 {
            break;
        }
    }
    let _ = std::fs::remove_file(&nocut);
    let _ = std::fs::remove_file(&mixed);
    assert!(n_null >= 20, "too few null-phase states: {n_null}");
    assert!(n_cut >= 20, "too few cut-phase states: {n_cut}");
}

#[test]
fn endpts_cut_parse_errors() {
    let dir = std::env::temp_dir();
    let mut tbl = builtin_json();
    tbl["mix"] = serde_json::json!({
        "value": [1, 1, 1, 1, 1],
        "static": [0, 0, 0, 0, 0],
        "cut": [1, 2, 3, 4]
    });
    let short = dir.join(format!(
        "arena-endpts-cut-short-{}.json",
        std::process::id()
    ));
    std::fs::write(&short, serde_json::to_vec(&tbl).unwrap()).unwrap();
    let e = EndptsTable::load(&short).unwrap_err();
    assert!(e.contains("mix.cut"), "{e}");
    assert!(e.contains("5") || e.contains("length"), "{e}");
    let _ = std::fs::remove_file(&short);

    tbl["mix"]["cut"] = serde_json::json!([1, 2, -0.1, 4, 5]);
    let neg = dir.join(format!("arena-endpts-cut-neg-{}.json", std::process::id()));
    std::fs::write(&neg, serde_json::to_vec(&tbl).unwrap()).unwrap();
    let e = EndptsTable::load(&neg).unwrap_err();
    assert!(e.contains("mix.cut"), "{e}");
    assert!(
        e.contains(">= 0") || e.contains("negative") || e.contains("0"),
        "{e}"
    );
    let _ = std::fs::remove_file(&neg);
}

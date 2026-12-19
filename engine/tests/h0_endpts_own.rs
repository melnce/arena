//! Optional `mix.own` / `mix.own_net`: bot-side leaf in the endpts mixture.

use arena_engine::{
    acting_player, apply, endpts_phase, legal_actions, load_endpts, load_replypts, mix_combine,
    new_game, policy_rng, Action, AnyPolicy, CardDb, CardId, EndptsOpts, EndptsTable, First,
    GameConfig, Phase, PlayerId, Policy, H0,
};

mod common;
use common::*;

const CHEAP_OFF: &str = "h0:nodes=150,k=1,oopen=1,tt=0,info=all";
const DEC_OFF: &str = "h0:nodes=400,k=1,oopen=1,tt=0,info=all";
const SEEDS: [u64; 4] = [11, 29, 47, 83];
const MIX_VALUE: [f64; 5] = [0.70, 0.55, 0.40, 0.25, 0.10];
const MIX_STATIC: [f64; 5] = [0.20, 0.35, 0.50, 0.65, 0.80];
const OWN_V: [f64; 5] = [0.3; 5];
const OWN_S: [f64; 5] = [0.2; 5];
const OWN_W: [f64; 5] = [0.5; 5];
const STATIC_NET: &str = "h0-value-v64";
const OWN_NET: &str = "h0-value-v65";
const CUT_ALL: [f64; 5] = [10.0; 5];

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

struct MixSpec {
    value: [f64; 5],
    static_w: [f64; 5],
    own: Option<serde_json::Value>,
    own_net: Option<&'static str>,
    net: Option<&'static str>,
    cut: Option<serde_json::Value>,
}

fn write_mix_table(tag: &str, spec: MixSpec) -> std::path::PathBuf {
    let mut tbl = builtin_json();
    let mut mix = serde_json::json!({ "value": spec.value, "static": spec.static_w });
    if let Some(own) = spec.own {
        mix["own"] = own;
    }
    if let Some(n) = spec.own_net {
        mix["own_net"] = serde_json::Value::String(n.to_string());
    }
    if let Some(n) = spec.net {
        mix["net"] = serde_json::Value::String(n.to_string());
    }
    if let Some(c) = spec.cut {
        mix["cut"] = c;
    }
    tbl["mix"] = mix;
    let path = std::env::temp_dir().join(format!(
        "arena-endpts-own-{tag}-{}.json",
        std::process::id()
    ));
    std::fs::write(&path, serde_json::to_vec(&tbl).expect("mix json")).expect("write mix");
    path
}

fn no_own() -> MixSpec {
    MixSpec {
        value: MIX_VALUE,
        static_w: MIX_STATIC,
        own: None,
        own_net: None,
        net: None,
        cut: None,
    }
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

fn net_eval(db: &CardDb, st: &arena_engine::State, who: PlayerId, net: &str) -> f64 {
    let h = parse_h0(&format!("h0:net={net}"));
    h.evaluate(db, st, who) as f64
}

/// (a) Tables without `own`: 60 decisions identical; values match the parent mix.
#[test]
fn endpts_own_absent_matches_parent() {
    let db = load_db();
    let missing = write_mix_table("a0", no_own());
    let null_own = write_mix_table(
        "a1",
        MixSpec {
            own: Some(serde_json::Value::Null),
            ..no_own()
        },
    );
    let spec_a = dec_spec(&missing);
    let spec_b = dec_spec(&null_own);
    let states = collect_decisions(&db, 60);
    assert!(states.len() >= 60, "too few decisions: {}", states.len());
    let mut mismatch = 0u32;
    for (st, seed) in states.iter().take(60) {
        let (ia, ib, va, vb) = choose_pair(&db, st, &spec_a, &spec_b, *seed);
        if ia != ib || va != vb {
            mismatch += 1;
        }
    }
    let _ = std::fs::remove_file(&null_own);
    assert_eq!(mismatch, 0, "no-own vs own:null mismatch {mismatch}/60");

    let spec = cheap_spec(&missing);
    let table = load_endpts(&missing.display().to_string()).expect("load");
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
    let _ = std::fs::remove_file(&missing);
    assert_eq!(n, 60, "collected {n} parent-formula states");
}

/// (b) `own` of five zeros with an `own_net`: identical to no `own`.
#[test]
fn endpts_own_zeros_match_no_own() {
    let db = load_db();
    let missing = write_mix_table("b0", no_own());
    let zeros = write_mix_table(
        "b1",
        MixSpec {
            own: Some(serde_json::json!([0.0, 0.0, 0.0, 0.0, 0.0])),
            own_net: Some(OWN_NET),
            ..no_own()
        },
    );
    let spec_a = dec_spec(&missing);
    let spec_b = dec_spec(&zeros);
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
    let _ = std::fs::remove_file(&missing);
    let _ = std::fs::remove_file(&zeros);
    assert_eq!(mismatch, 0, "own=0 vs no own mismatch {mismatch}/60");
}

fn formula_loop(cut: bool) {
    let db = load_db();
    let stems = meta_stems();
    let path = write_mix_table(
        if cut { "c-cut" } else { "c-plain" },
        MixSpec {
            value: OWN_V,
            static_w: OWN_S,
            own: Some(serde_json::json!(OWN_W)),
            own_net: Some(OWN_NET),
            net: Some(STATIC_NET),
            cut: if cut {
                Some(serde_json::json!(CUT_ALL))
            } else {
                None
            },
        },
    );
    let table = load_endpts(&path.display().to_string()).expect("load");
    let spec = cheap_spec(&path);
    let mut n = 0u32;
    let mut si = 0usize;
    let mut seed = 7u64;
    while n < 200 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 3) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(31);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if acting_player(st) == me || !matches!(st.phase, Phase::Main) || n >= 200 {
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
            let s = -net_eval(&db, st, me.opponent(), STATIC_NET);
            let u = net_eval(&db, st, me, OWN_NET);
            let cut_v = if cut { Some(CUT_ALL[phase]) } else { None };
            let want = mix_combine(
                (OWN_V[phase], OWN_S[phase]),
                cut_v,
                v_off as f64,
                s,
                pts,
                OWN_W[phase],
                u,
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
                    "own mix {v_on} vs {want_c} off={v_off} s={s} u={u} pts={pts} p={phase} n={n} cut={cut}"
                );
                n += 1;
            }
        });
        if seed > 200_000 {
            break;
        }
    }
    let _ = std::fs::remove_file(&path);
    assert_eq!(n, 200, "collected {n} after-own-turn states (cut={cut})");
}

/// (c) 200 after-own-turn states: `opponent_value` matches the formula, with and without a cut.
#[test]
fn endpts_own_opponent_value_formula() {
    formula_loop(false);
    formula_loop(true);
}

/// (d) Sabotage: `u` from the opponent's side, and `u` negated, both fail (c).
#[test]
fn endpts_own_sabotage() {
    let db = load_db();
    let path = write_mix_table(
        "d1",
        MixSpec {
            value: OWN_V,
            static_w: OWN_S,
            own: Some(serde_json::json!(OWN_W)),
            own_net: Some(OWN_NET),
            net: Some(STATIC_NET),
            cut: None,
        },
    );
    let mix_spec = cheap_spec(&path);
    let table = load_endpts(&path.display().to_string()).expect("load");
    let a = load_meta("meta-forest-combo");
    let b = load_meta("meta-sword-rally");
    let mut samples = Vec::new();
    play_random_main_states(&db, &a, &b, 3, |st, after| {
        if samples.len() >= 24 {
            return;
        }
        if let Some((me, _)) = after {
            if arena_engine::acting_player(st) != me {
                samples.push((st.clone(), me));
            }
        }
    });
    assert!(samples.len() >= 8, "need after-turn samples");

    let honest_ok = |st: &arena_engine::State, me: PlayerId, mut on: H0| -> bool {
        let mut off = parse_h0(CHEAP_OFF);
        let v_off = off.opponent_value(&db, st, me);
        let v_on = on.opponent_value(&db, st, me);
        if is_won_or_lost(v_off, off.wv) {
            return (v_on - v_off).abs() < 1e-5;
        }
        let pts = table.points(&db, st, me);
        let phase = endpts_phase(st, me) as usize;
        let s = -net_eval(&db, st, me.opponent(), STATIC_NET);
        let u = net_eval(&db, st, me, OWN_NET);
        let want = mix_combine(
            (OWN_V[phase], OWN_S[phase]),
            None,
            v_off as f64,
            s,
            pts,
            OWN_W[phase],
            u,
        );
        if want.abs() >= f64::from(off.wv) - 1e-2 {
            return true;
        }
        (v_on as f64 - want).abs() < 1e-3
    };

    let mut base_ok = 0u32;
    for (st, me) in &samples {
        if honest_ok(st, *me, parse_h0(&mix_spec)) {
            base_ok += 1;
        }
    }
    assert!(base_ok > 0, "baseline mix.own formula never matches");

    let sabotages = [
        (
            "u from the opponent's side",
            EndptsOpts {
                mix_own_opp_side: true,
                ..EndptsOpts::ALL
            },
        ),
        (
            "u negated",
            EndptsOpts {
                mix_own_negate: true,
                ..EndptsOpts::ALL
            },
        ),
    ];
    eprintln!("own sabotage (which checks fail):");
    eprintln!("  baseline: mix own formula {base_ok}/{}", samples.len());
    for (label, opts) in sabotages {
        let mut fail = 0u32;
        for (st, me) in &samples {
            let mut on = parse_h0(&mix_spec);
            on.endpts_opts = opts;
            if !honest_ok(st, *me, on) {
                fail += 1;
            }
        }
        eprintln!("  {label}: formula_fail {fail}/{}", samples.len());
        assert!(fail > 0, "{label}: mix own formula still matches");
    }
    let _ = std::fs::remove_file(&path);
}

fn other_card(st: &arena_engine::State, who: PlayerId) -> Option<CardId> {
    let have = st.player(who).hand.first()?.card;
    st.player(who)
        .starting_deck
        .iter()
        .copied()
        .chain(st.player(who.opponent()).starting_deck.iter().copied())
        .find(|&c| c != have)
}

/// (e) `u` sees the bot's hand and not the hidden opponent hand.
#[test]
fn endpts_own_hand_visibility() {
    let db = load_db();
    let path = write_mix_table(
        "e1",
        MixSpec {
            value: OWN_V,
            static_w: OWN_S,
            own: Some(serde_json::json!(OWN_W)),
            own_net: Some(OWN_NET),
            net: Some(STATIC_NET),
            cut: None,
        },
    );
    let on = parse_h0(&cheap_spec(&path));
    let stems = meta_stems();
    let mut found_me = false;
    let mut found_opp = false;
    let mut si = 0usize;
    let mut seed = 11u64;
    while (!found_me || !found_opp) && seed < 80_000 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 2) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(19);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if acting_player(st) == me || !matches!(st.phase, Phase::Main) {
                return;
            }
            let opp = me.opponent();
            let u0 = on.endpts_own(&db, st, me).expect("own_net");
            if !found_me {
                if let Some(other) = other_card(st, me) {
                    if !st.player(me).hand.is_empty() {
                        let mut st_me = st.clone();
                        st_me.player_mut(me).hand[0].card = other;
                        let u1 = on
                            .endpts_own_with_vocab_origin(&db, st, &st_me, me)
                            .expect("own me-hand");
                        if (u0 - u1).abs() > 1e-5 {
                            found_me = true;
                        }
                    }
                }
            }
            if !found_opp && !st.player(opp).hand.is_empty() {
                if let Some(other) = other_card(st, opp) {
                    let mut st_opp = st.clone();
                    st_opp.player_mut(opp).hand[0].card = other;
                    let u2 = on
                        .endpts_own_with_vocab_origin(&db, st, &st_opp, me)
                        .expect("own opp-hand");
                    assert!(
                        (u0 - u2).abs() < 1e-5,
                        "u changed with hidden opp hand: {u0} vs {u2}"
                    );
                    found_opp = true;
                }
            }
        });
    }
    let _ = std::fs::remove_file(&path);
    assert!(found_me, "never found a bot-hand change that moves u");
    assert!(found_opp, "never checked a hidden-hand change");
}

/// (f) `static[p] == 0` without a cut: same value whether or not `s` is computed;
/// the static network is not evaluated.
#[test]
fn endpts_own_skips_static_when_zero() {
    let db = load_db();
    let stems = meta_stems();
    let with_net = write_mix_table(
        "f0",
        MixSpec {
            value: OWN_V,
            static_w: [0.0; 5],
            own: Some(serde_json::json!(OWN_W)),
            own_net: Some(OWN_NET),
            net: Some(STATIC_NET),
            cut: None,
        },
    );
    let no_net = write_mix_table(
        "f1",
        MixSpec {
            value: OWN_V,
            static_w: [0.0; 5],
            own: Some(serde_json::json!(OWN_W)),
            own_net: Some(OWN_NET),
            net: None,
            cut: None,
        },
    );
    let spec_a = cheap_spec(&with_net);
    let spec_b = cheap_spec(&no_net);
    let mut n = 0u32;
    let mut si = 0usize;
    let mut seed = 13u64;
    while n < 20 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 4) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(17);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if acting_player(st) == me || !matches!(st.phase, Phase::Main) || n >= 20 {
                return;
            }
            let mut with = parse_h0(&spec_a);
            let mut without = parse_h0(&spec_b);
            with.reset_stats();
            let va = with.opponent_value(&db, st, me);
            let vb = without.opponent_value(&db, st, me);
            assert!(
                (va - vb).abs() < 1e-5,
                "static=0 with/without mix.net: {va} vs {vb}"
            );
            assert_eq!(
                with.stats.endpts_mix_static, 0,
                "static network was evaluated ({})",
                with.stats.endpts_mix_static
            );
            n += 1;
        });
        if seed > 80_000 {
            break;
        }
    }
    let _ = std::fs::remove_file(&with_net);
    let _ = std::fs::remove_file(&no_net);
    assert!(n >= 20, "too few skip-static states: {n}");
}

/// (h) Refusals: non-zero `own` without `own_net`, `own_net` without `own`,
/// `own` length ≠ 5, and `replypts=` with a non-zero `own`.
#[test]
fn endpts_own_parse_errors() {
    let dir = std::env::temp_dir();
    let mut tbl = builtin_json();
    tbl["mix"] = serde_json::json!({
        "value": [1, 1, 1, 1, 1],
        "static": [0, 0, 0, 0, 0],
        "own": [0.1, 0, 0, 0, 0]
    });
    let no_net = dir.join(format!(
        "arena-endpts-own-nonet-{}.json",
        std::process::id()
    ));
    std::fs::write(&no_net, serde_json::to_vec(&tbl).unwrap()).unwrap();
    let e = EndptsTable::load(&no_net).unwrap_err();
    assert!(e.contains("own_net"), "{e}");
    let _ = std::fs::remove_file(&no_net);

    tbl["mix"] = serde_json::json!({
        "value": [1, 1, 1, 1, 1],
        "static": [0, 0, 0, 0, 0],
        "own_net": OWN_NET
    });
    let no_own = dir.join(format!(
        "arena-endpts-own-noown-{}.json",
        std::process::id()
    ));
    std::fs::write(&no_own, serde_json::to_vec(&tbl).unwrap()).unwrap();
    let e = EndptsTable::load(&no_own).unwrap_err();
    assert!(e.contains("mix.own"), "{e}");
    let _ = std::fs::remove_file(&no_own);

    tbl["mix"] = serde_json::json!({
        "value": [1, 1, 1, 1, 1],
        "static": [0, 0, 0, 0, 0],
        "own": [0.1, 0.2, 0.3, 0.4],
        "own_net": OWN_NET
    });
    let short = dir.join(format!(
        "arena-endpts-own-short-{}.json",
        std::process::id()
    ));
    std::fs::write(&short, serde_json::to_vec(&tbl).unwrap()).unwrap();
    let e = EndptsTable::load(&short).unwrap_err();
    assert!(e.contains("mix.own"), "{e}");
    assert!(e.contains("5") || e.contains("length"), "{e}");
    let _ = std::fs::remove_file(&short);

    tbl["mix"] = serde_json::json!({
        "value": [0, 0, 0, 0, 0],
        "static": [1, 1, 1, 1, 1],
        "own": [0.2, 0, 0, 0, 0],
        "own_net": OWN_NET
    });
    let reply = dir.join(format!(
        "arena-endpts-own-reply-{}.json",
        std::process::id()
    ));
    std::fs::write(&reply, serde_json::to_vec(&tbl).unwrap()).unwrap();
    let e = load_replypts(&reply.display().to_string()).unwrap_err();
    assert!(e.contains("replypts") && e.contains("own"), "{e}");
    let e = AnyPolicy::parse_spec(&format!("h0:replypts={}", reply.display())).unwrap_err();
    assert!(e.contains("replypts") && e.contains("own"), "{e}");
    let _ = std::fs::remove_file(&reply);
}

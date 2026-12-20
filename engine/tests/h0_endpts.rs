//! `endpts=`: measured points for the position at the end of the bot's turn.

use std::time::Instant;

use arena_engine::encode::{EncodingVersion, IDS_OPP_BOARD, IDS_OWN_BOARD, LEN_V1, LEN_V2};
use arena_engine::{
    acting_player, apply, apply_neutral, builtin_endpts, determinize_block, encode_with_vocab,
    endpts_numbers, endpts_own_turn, endpts_phase, fingerprint_starting, kill_det, kill_roll,
    legal_actions, load_endpts, new_game, phase_from_t, policy_rng, vocab, world, Action,
    AnyPolicy, CardDb, CardId, CardKind, EndptsOpts, EndptsTable, First, GameConfig, H0Job,
    JobStep, KillDetOutcome, KillRollOutcome, Phase, PlayerId, Policy, PvEnd, WorldOutcome,
    Xoshiro256ss, BUILTIN_ENDPTS_NAME, H0, NUMBER_NAMES,
};

mod common;
use common::*;

const ON: &str = "h0:endpts=h0-endpts-v1";
const CHEAP_OFF: &str = "h0:nodes=150,k=1,oopen=1,tt=0,info=all";
const CHEAP_ON: &str = "h0:nodes=150,k=1,oopen=1,tt=0,info=all,endpts=h0-endpts-v1";
/// Decisions need enough nodes that lines finish the turn; 150 left the
/// change share just under 15 %.
const DEC_OFF: &str = "h0:nodes=400,k=1,oopen=1,tt=0,info=all";
const DEC_ON: &str = "h0:nodes=400,k=1,oopen=1,tt=0,info=all,endpts=h0-endpts-v1";
const SEEDS: [u64; 4] = [11, 29, 47, 83];
const SERVED: &str = "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=h0-value-v106,mull=leaf,mulls=256";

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

fn spendable_ref(costs: &[i32], cap: i32) -> i32 {
    if cap <= 0 {
        return 0;
    }
    let mut bits: u32 = 1;
    let mask = if cap >= 31 {
        u32::MAX
    } else {
        (1u32 << (cap + 1)) - 1
    };
    for &c in costs {
        if c <= 0 || c > cap {
            continue;
        }
        bits |= bits << c;
        bits &= mask;
    }
    (32 - bits.leading_zeros() as i32) - 1
}

/// Numbers reconstructed from encoding v3, matching `endpts_reference.py`.
fn numbers_from_encode(db: &CardDb, state: &arena_engine::State, me: PlayerId) -> [f64; 49] {
    let voc = vocab(state);
    let obs = encode_with_vocab(state, me, &voc, EncodingVersion::V3, Some(db));
    let f = &obs.features;
    let ids = &obs.ids;
    let mut own = Vec::new();
    let mut opp = Vec::new();
    for s in 0..5 {
        if ids[IDS_OWN_BOARD + s] != 0 {
            let b = &f[153 + 20 * s..173 + 20 * s];
            own.push(b.to_vec());
        }
        if ids[IDS_OPP_BOARD + s] != 0 {
            let b = &f[253 + 20 * s..273 + 20 * s];
            opp.push(b.to_vec());
        }
    }
    let mine: Vec<&[f32]> = own
        .iter()
        .filter(|b| b[19] == 1.0)
        .map(|b| b.as_slice())
        .collect();
    let his: Vec<&[f32]> = opp
        .iter()
        .filter(|b| b[19] == 1.0)
        .map(|b| b.as_slice())
        .collect();
    let hand: Vec<usize> = (0..9).filter(|&j| ids[j] != 0).collect();
    let cost: Vec<f32> = hand.iter().map(|&j| f[99 + j]).collect();
    let top = f[44] + 1.0;
    let kind: Vec<Option<CardKind>> = hand
        .iter()
        .map(|&j| db.card(CardId(ids[j])).ok().map(|c| c.kind()))
        .collect();
    let guarded = |b: &[f32]| b[10] > 0.0 || b[11] > 0.0 || b[12] > 0.0 || b[13] > 0.0;
    let costs_i: Vec<i32> = cost.iter().map(|c| *c as i32).collect();
    let mut out = [0.0f64; 49];
    let vals: [f64; 49] = [
        f[41] as f64,
        f[70] as f64,
        f[56] as f64,
        f[46] as f64,
        f[47] as f64,
        f[58] as f64,
        f[87] as f64,
        f[49] as f64,
        f[51] as f64,
        f[52] as f64,
        f[53] as f64,
        mine.len() as f64,
        his.len() as f64,
        (own.len() - mine.len()) as f64,
        (opp.len() - his.len()) as f64,
        mine.iter().map(|b| b[0] as f64).sum(),
        his.iter().map(|b| b[0] as f64).sum(),
        mine.iter().map(|b| b[1] as f64).sum(),
        his.iter().map(|b| b[1] as f64).sum(),
        mine.iter().map(|b| b[5] as f64).sum(),
        his.iter().map(|b| b[5] as f64).sum(),
        f[43] as f64,
        (f[563] + f[564]) as f64,
        f[57] as f64,
        f[85] as f64,
        his.iter().map(|b| b[0]).fold(0.0f32, f32::max) as f64,
        cost.iter().filter(|c| **c <= top).count() as f64,
        cost.iter().map(|c| *c as f64).sum(),
        mine.iter().map(|b| b[3] as f64).sum(),
        his.iter().map(|b| b[3] as f64).sum(),
        mine.iter()
            .filter(|b| b[5] == 0.0)
            .map(|b| b[0] as f64)
            .sum(),
        kind.iter()
            .filter(|k| matches!(k, Some(CardKind::Follower)))
            .count() as f64,
        kind.iter()
            .filter(|k| matches!(k, Some(CardKind::Spell)))
            .count() as f64,
        hand.iter().map(|&j| f[108 + j] as f64).sum(),
        f[562] as f64,
        f[554..557].iter().map(|x| *x as f64).sum(),
        f[545..548].iter().map(|x| *x as f64).sum(),
        f[567..572].iter().map(|x| *x as f64).sum(),
        f[572..577].iter().map(|x| *x as f64).sum(),
        mine.iter().filter(|b| guarded(b)).count() as f64,
        his.iter().filter(|b| guarded(b)).count() as f64,
        mine.iter().map(|b| b[8] as f64).sum(),
        his.iter().map(|b| b[8] as f64).sum(),
        spendable_ref(&costs_i, 10.min(top as i32).max(0)) as f64,
        mine.iter().map(|b| b[0]).fold(0.0f32, f32::max) as f64,
        mine.iter().filter(|b| b[1] <= 2.0).count() as f64,
        f[59..64].iter().map(|x| *x as f64).sum(),
        hand.iter().map(|&j| f[126 + j] as f64).sum(),
        cost.iter().filter(|c| **c > top + 1.0).count() as f64,
    ];
    out.copy_from_slice(&vals);
    let _ = (LEN_V1, LEN_V2);
    out
}

fn builtin_json() -> serde_json::Value {
    let path = repo_root().join("engine/models/h0-endpts-v1.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("endpts json")).expect("parse")
}

fn no_mix_path() -> std::path::PathBuf {
    repo_root().join("engine/tests/fixtures/endpts-no-mix.json")
}

fn no_mix_json() -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(no_mix_path()).expect("no-mix json"))
        .expect("parse")
}

fn no_mix_table() -> std::sync::Arc<EndptsTable> {
    EndptsTable::load(no_mix_path()).expect("load no-mix")
}

const MIX_VALUE: [f64; 5] = [0.70, 0.55, 0.40, 0.25, 0.10];
const MIX_STATIC: [f64; 5] = [0.20, 0.35, 0.50, 0.65, 0.80];

fn write_mix_table(tag: &str, value: [f64; 5], static_w: [f64; 5]) -> std::path::PathBuf {
    let mut tbl = no_mix_json();
    tbl["mix"] = serde_json::json!({ "value": value, "static": static_w });
    let path = std::env::temp_dir().join(format!(
        "arena-endpts-mix-{tag}-{}.json",
        std::process::id()
    ));
    std::fs::write(&path, serde_json::to_vec(&tbl).expect("mix json")).expect("write mix");
    path
}

fn cheap_endpts_spec(path: &std::path::Path) -> String {
    format!(
        "h0:nodes=150,k=1,oopen=1,tt=0,info=all,endpts={}",
        path.display()
    )
}

fn dec_endpts_spec(path: &std::path::Path) -> String {
    format!(
        "h0:nodes=400,k=1,oopen=1,tt=0,info=all,endpts={}",
        path.display()
    )
}

fn name_index() -> std::collections::HashMap<&'static str, usize> {
    NUMBER_NAMES
        .iter()
        .enumerate()
        .map(|(i, n)| (*n, i))
        .collect()
}

/// Term arithmetic from the JSON file on encode-v3 numbers (independent of `EndptsTable::points`).
fn ref_points(
    db: &CardDb,
    state: &arena_engine::State,
    me: PlayerId,
    tbl: &serde_json::Value,
    idx: &std::collections::HashMap<&str, usize>,
) -> f64 {
    let nums = numbers_from_encode(db, state, me);
    let terms = tbl["terms"].as_array().expect("terms");
    let n = terms.len();
    let own_fp = fingerprint_starting(state.player(me));
    let opp_fp = fingerprint_starting(state.player(me.opponent()));
    let phase = endpts_phase(state, me) as usize;
    let mut w: Vec<f64> = if let Some(d) = tbl["decks"].get(&own_fp) {
        d["points"][phase]
            .as_array()
            .expect("points row")
            .iter()
            .map(|x| x.as_f64().expect("w"))
            .collect()
    } else {
        tbl["other"][phase]
            .as_array()
            .expect("other row")
            .iter()
            .map(|x| x.as_f64().expect("w"))
            .collect()
    };
    assert_eq!(w.len(), n);
    if let Some(against) = tbl["decks"].get(&opp_fp).and_then(|d| d.get("against")) {
        for (i, x) in against[phase]
            .as_array()
            .expect("against")
            .iter()
            .enumerate()
        {
            w[i] += x.as_f64().expect("aw");
        }
    }
    let mut total = 0.0;
    for (i, t) in terms.iter().enumerate() {
        let a = t["a"].as_str().expect("a");
        let mut x = nums[*idx.get(a).expect(a)];
        if let Some(below) = t.get("below").and_then(|v| v.as_f64()) {
            x = (below - x).max(0.0);
        }
        if let Some(b) = t.get("b").and_then(|v| v.as_str()) {
            x *= nums[*idx.get(b).expect(b)];
        }
        total += w[i] * x;
    }
    total
}

fn assert_numbers_match(db: &CardDb, state: &arena_engine::State, me: PlayerId, where_: &str) {
    let got = endpts_numbers(db, state, me);
    let want = numbers_from_encode(db, state, me);
    for i in 0..49 {
        let g = got[i];
        let w = want[i];
        let g32 = g as f32;
        let w32 = w as f32;
        assert!(
            g32 == w32 || (g - w).abs() < 1e-5,
            "{where_} {me:?} {}: got {g} want {w} (f32 {g32} vs {w32})",
            NUMBER_NAMES[i]
        );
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
            Some(arena_engine::acting_player(&state))
        } else {
            None
        };
        let before = if is_end { Some(state.clone()) } else { None };
        if apply(db, &mut state, legal[idx].clone()).is_err() {
            break;
        }
        if let (Some(me), Some(before)) = (ender, before) {
            if matches!(state.phase, Phase::Main) {
                on_main(&state, Some((me, before)));
            }
        }
        nact += 1;
        if state.turn > 16 {
            break;
        }
    }
}

fn drive_job(spec: &str, db: &CardDb, st: &arena_engine::State, seed: u64) -> usize {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, .. } => return index as usize,
            JobStep::Kill { roll } => {
                if roll {
                    let out: KillRollOutcome = kill_roll(db, st, spec, seed).expect("kill_roll");
                    step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
                } else {
                    let out: KillDetOutcome = kill_det(db, st, spec, seed).expect("kill_det");
                    step = job.provide_kill_det(db, out).expect("provide_kill_det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Tasks { .. } => panic!("unexpected plans tasks step"),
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

fn is_won_or_lost(v: f32, wv: f32) -> bool {
    v == 1.0e9 || v == -1.0e9 || v == wv || v == -wv
}

/// Replay the PV until the bot's turn is over — the `opponent_reply` entry.
fn line_end_from_pv(
    db: &CardDb,
    start: &arena_engine::State,
    me: PlayerId,
    pv: &[arena_engine::NeutralAction],
) -> Option<arena_engine::State> {
    let mut s = start.clone();
    for neu in pv {
        if acting_player(&s) != me || matches!(s.phase, Phase::Terminal) {
            return Some(s);
        }
        if apply_neutral(db, &mut s, neu).is_err() {
            return None;
        }
    }
    Some(s)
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

#[test]
fn endpts_spec_round_trips() {
    for spec in [
        "h0:endpts=h0-endpts-v1",
        "h0:nodes=80,endpts=h0-endpts-v1",
        CHEAP_ON,
    ] {
        let parsed = AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}"));
        assert!(
            parsed.spec().contains("endpts=h0-endpts-v1"),
            "{}",
            parsed.spec()
        );
        let again = AnyPolicy::parse_spec(&parsed.spec()).unwrap();
        assert_eq!(again, parsed);
    }
    let off = AnyPolicy::parse_spec("h0").unwrap();
    assert_eq!(off.spec(), "h0");
    assert!(!off.spec().contains("endpts"));
    let cheap = AnyPolicy::parse_spec(CHEAP_OFF).unwrap();
    assert!(!cheap.spec().contains("endpts"));
}

#[test]
fn endpts_spec_errors() {
    let e = AnyPolicy::parse_spec("h0:value=v0,endpts=h0-endpts-v1").unwrap_err();
    assert!(e.contains("endpts requires net="), "{e}");
    let e = AnyPolicy::parse_spec("h0:endpts=").unwrap_err();
    assert!(e.contains("endpts"), "{e}");
    let missing = "/no/such/endpts.json";
    let e = AnyPolicy::parse_spec(&format!("h0:endpts={missing}")).unwrap_err();
    assert!(e.contains(missing), "{e}");
}

#[test]
fn endpts_h0_fields_eq() {
    let a = parse_h0(ON);
    let b = parse_h0(ON);
    assert_eq!(a.endpts_path.as_deref(), Some(BUILTIN_ENDPTS_NAME));
    assert_eq!(AnyPolicy::H0(a.clone()), AnyPolicy::H0(b));
    let off = parse_h0("h0");
    assert!(off.endpts_path.is_none());
    assert_ne!(AnyPolicy::H0(a), AnyPolicy::H0(off));
}

#[test]
fn endpts_builtin_parses() {
    let t = builtin_endpts();
    assert!(t.n_terms() > 0);
    let _ = load_endpts(BUILTIN_ENDPTS_NAME).expect("load name");
}

#[test]
fn endpts_phase_table() {
    eprintln!("endpts phase (T, first) -> phase; T is me.turns_taken");
    for first in [true, false] {
        for t in 1u32..=12 {
            let p = phase_from_t(t, first);
            eprintln!("  T={t} first={first} -> {p}");
            let unlock = if first { 5 } else { 4 };
            let want = if t <= 2 {
                0
            } else if t < unlock {
                1
            } else if t < unlock + 2 {
                2
            } else if t <= 8 {
                3
            } else {
                4
            };
            assert_eq!(p, want, "T={t} first={first}");
        }
    }
}

#[test]
fn endpts_numbers_and_points_on_random_games() {
    let db = load_db();
    let stems = meta_stems();
    assert_eq!(stems.len(), 16);
    let table = builtin_endpts();
    let tbl = builtin_json();
    let idx = name_index();
    let mut games = 0u32;
    let mut states = 0u32;
    let mut after_end = 0u32;
    for (si, stem) in stems.iter().enumerate() {
        let a = load_meta(stem);
        let b = load_meta(&stems[(si + 5) % stems.len()]);
        for g in 0..4u64 {
            let seed = 1000 + si as u64 * 17 + g;
            play_random_main_states(&db, &a, &b, seed, |st, after| {
                states += 1;
                for me in [PlayerId::A, PlayerId::B] {
                    assert_numbers_match(&db, st, me, "main");
                    let t_engine = endpts_own_turn(st, me);
                    assert_eq!(
                        t_engine,
                        st.player(me).turns_taken,
                        "T must equal me.turns_taken (active={} first={:?} turn={} me={me:?})",
                        st.active == me,
                        st.first,
                        st.turn
                    );
                    let pts = table.points(&db, st, me);
                    let pts2 = table.points(&db, st, me);
                    assert!((pts - pts2).abs() < 1e-12);
                    let want = ref_points(&db, st, me, &tbl, &idx);
                    assert!(
                        (pts - want).abs() < 1e-3,
                        "points {pts} vs ref {want} {me:?}"
                    );
                }
                if let Some((me, before)) = after {
                    after_end += 1;
                    assert_numbers_match(&db, &before, me, "before end_turn");
                    assert_numbers_match(&db, st, me, "after end_turn");
                    let pb = table.points(&db, &before, me);
                    let pa = table.points(&db, st, me);
                    let wb = ref_points(&db, &before, me, &tbl, &idx);
                    let wa = ref_points(&db, st, me, &tbl, &idx);
                    assert!(
                        (pb - wb).abs() < 1e-3,
                        "before end_turn points {pb} vs {wb}"
                    );
                    assert!((pa - wa).abs() < 1e-3, "after end_turn points {pa} vs {wa}");
                    let t_before = endpts_own_turn(&before, me);
                    let t_after = endpts_own_turn(st, me);
                    assert_eq!(
                        t_before, t_after,
                        "T must be the same on both sides of end_turn (me={me:?} turn_before={} turn_after={} first={:?})",
                        before.turn, st.turn, st.first
                    );
                    assert_eq!(endpts_phase(&before, me), endpts_phase(st, me));
                }
            });
            games += 1;
        }
    }
    assert_eq!(games, 64);
    assert!(states > 100, "too few main states: {states}");
    assert!(after_end > 20, "too few post-end_turn states: {after_end}");
    eprintln!("endpts numbers: {states} main states, {after_end} after end_turn, 64 games");
}

#[test]
fn endpts_opponent_value_delta() {
    let db = load_db();
    let stems = meta_stems();
    let table = no_mix_table();
    let cheap_on = cheap_endpts_spec(&no_mix_path());
    let mut n = 0u32;
    let mut terminal = 0u32;
    let mut si = 0usize;
    let mut seed = 7u64;
    while n < 200 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 3) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(31);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if n >= 200 {
                return;
            }
            if !matches!(st.phase, Phase::Main) {
                return;
            }
            if arena_engine::acting_player(st) == me {
                return;
            }
            let mut off = parse_h0(CHEAP_OFF);
            let mut on = parse_h0(&cheap_on);
            let v_off = off.opponent_value(&db, st, me);
            let v_on = on.opponent_value(&db, st, me);
            let pts = table.points(&db, st, me);
            if is_won_or_lost(v_off, off.wv) {
                terminal += 1;
                assert!(
                    (v_on - v_off).abs() < 1e-6,
                    "terminal must stay plain: off={v_off} on={v_on}"
                );
                n += 1;
            } else {
                let unclamped = v_off as f64 + pts;
                if unclamped.abs() >= f64::from(off.wv) - 1e-2 {
                    assert!(
                        v_on.abs() < off.wv && !is_won_or_lost(v_on, off.wv),
                        "clamped value must stay strictly inside ±wv: on={v_on} wv={}",
                        off.wv
                    );
                } else {
                    let d = v_on as f64 - v_off as f64;
                    assert!(
                        (d - pts).abs() < 1e-3,
                        "delta {d} vs points {pts} off={v_off} on={v_on} n={n}"
                    );
                    n += 1;
                }
            }
        });
        if seed > 50_000 {
            break;
        }
    }
    assert_eq!(n, 200, "collected {n} after-own-turn states");
    eprintln!("opponent_value delta: {n} states, {terminal} terminal/won/lost");
}

#[test]
fn endpts_decisions() {
    let db = load_db();
    let stems = meta_stems();
    assert_eq!(stems.len(), 16);
    let table = builtin_endpts();
    let mut total = 0u32;
    let mut multi = 0u32;
    let mut changed = 0u32;
    let mut search_n = 0u32;
    let mut ident = 0u32;
    let mut ident_ok = 0u32;
    for (si, stem) in stems.iter().enumerate() {
        let meta = load_meta(stem);
        let opp = load_meta(&stems[(si + 7) % stems.len()]);
        for meta_second in [false, true] {
            let (deck_a, deck_b, me) = if meta_second {
                (opp.as_slice(), meta.as_slice(), PlayerId::B)
            } else {
                (meta.as_slice(), opp.as_slice(), PlayerId::A)
            };
            for &seed in &SEEDS {
                let Ok(mut st) = new_game(
                    &db,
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
                skip_mulligan(&db, &mut st);
                let mut nact = 0u32;
                while st.winner.is_none() && nact < 200 {
                    if st.player(me).turns_taken > 8 && st.active != me {
                        break;
                    }
                    if st.player(me).turns_taken > 8
                        && st.active == me
                        && st.player(me).turns_taken > 8
                    {
                        break;
                    }
                    let legal = legal_actions(&db, &st);
                    if legal.is_empty() {
                        break;
                    }
                    let bot_turn = arena_engine::acting_player(&st) == me
                        && matches!(st.phase, Phase::Main)
                        && st.player(me).turns_taken >= 1
                        && st.player(me).turns_taken <= 8;
                    if bot_turn && legal.len() > 1 {
                        let bot_seed = seed ^ 0xC0FFEE ^ nact as u64;
                        let mut off = parse_h0(DEC_OFF);
                        off.arm_explain();
                        let off_idx = off.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                        let off_rec = off.take_explain().expect("off explain");
                        let mut on = parse_h0(DEC_ON);
                        on.arm_explain();
                        let on_idx = on.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                        let on_rec = on.take_explain().expect("on explain");
                        assert!(on_rec.endpts.is_some(), "endpts missing from explain");
                        assert!(off_rec.endpts.is_none(), "endpts present with key off");
                        if on_rec.path == arena_engine::ChoosePath::Search {
                            search_n += 1;
                            let mut best = f32::NEG_INFINITY;
                            let mut best_i = usize::MAX;
                            let mut any_points = false;
                            let base = on_rec.endpts.as_ref().map(|e| e.base).unwrap_or(0.0);
                            for c in on_rec.candidates.iter() {
                                if c.root_agg > best
                                    || (c.root_agg == best && c.legal_index < best_i)
                                {
                                    best = c.root_agg;
                                    best_i = c.legal_index;
                                }
                                any_points |= c.worlds.iter().any(|w| w.points.is_some());
                                let Some(w) = c
                                    .worlds
                                    .iter()
                                    .filter(|w| !w.skipped && w.points.is_some())
                                    .max_by(|a, b| a.clamped.total_cmp(&b.clamped))
                                else {
                                    continue;
                                };
                                let Some(end) = line_end_from_pv(&db, &st, me, &w.pv) else {
                                    continue;
                                };
                                if acting_player(&end) == me {
                                    continue;
                                }
                                let pts = table.points(&db, &end, me);
                                let d = w.points.unwrap();
                                ident += 1;
                                if (d - (pts - base)).abs() < 1e-2 {
                                    ident_ok += 1;
                                }
                            }
                            assert_eq!(
                                on_idx, best_i,
                                "{stem} seed={seed} chosen {on_idx} best_root {best_i}"
                            );
                            assert_eq!(on_rec.chosen_index, on_idx);
                            assert!(any_points, "{stem} seed={seed}: no world carried points");
                        }
                        total += 1;
                        if legal.len() > 3 {
                            multi += 1;
                            if on_idx != off_idx {
                                changed += 1;
                            }
                        }
                    }
                    let idx = {
                        let mut rng = policy_rng(seed ^ 0x111 ^ nact as u64);
                        rng.gen_range(legal.len() as u32) as usize
                    };
                    if apply(&db, &mut st, legal[idx].clone()).is_err() {
                        break;
                    }
                    nact += 1;
                }
            }
        }
    }
    let share = if multi == 0 {
        0.0
    } else {
        changed as f64 / multi as f64
    };
    eprintln!(
        "endpts decisions: total={total} search={search_n} multi>3={multi} changed={changed} ({:.1}%) ident={ident_ok}/{ident}",
        100.0 * share
    );
    assert!(multi > 20, "too few multi-move decisions: {multi}");
    assert!(
        share >= 0.15,
        "changed {changed}/{multi} = {share:.3} < 0.15 (dead key?)"
    );
    assert!(
        ident >= 10 && ident_ok * 4 >= ident * 3,
        "world.points vs points(end)−base: {ident_ok}/{ident}"
    );
}

#[test]
fn endpts_phase_from_real_games() {
    let db = load_db();
    let a = load_meta("meta-sword-rally");
    let b = load_meta("meta-rune-spell");
    let mut checked = 0u32;
    play_random_main_states(&db, &a, &b, 42, |st, after| {
        for me in [PlayerId::A, PlayerId::B] {
            let t = endpts_own_turn(st, me);
            assert_eq!(t, st.player(me).turns_taken);
            assert_eq!(endpts_phase(st, me), phase_from_t(t, st.first == me));
        }
        if let Some((me, before)) = after {
            checked += 1;
            assert_eq!(endpts_own_turn(&before, me), endpts_own_turn(st, me));
            assert_eq!(endpts_phase(&before, me), endpts_phase(st, me));
        }
    });
    assert!(checked > 4);
}

#[test]
fn endpts_key_off_explain_omits_field() {
    let db = load_db();
    let a = load_meta("meta-haven-evo");
    let b = load_meta("meta-dragon-ramp");
    let mut st = new_game(
        &db,
        GameConfig {
            seed: 5,
            deck_a: a,
            deck_b: b,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("game");
    skip_mulligan(&db, &mut st);
    let legal = legal_actions(&db, &st);
    let mut h = parse_h0(CHEAP_OFF);
    h.arm_explain();
    let _ = h.choose(&db, &st, &legal, &mut policy_rng(5));
    let rec = h.take_explain().expect("explain");
    let json = serde_json::to_string(&rec).unwrap();
    assert!(
        !json.contains("\"endpts\""),
        "endpts must be omitted when the key is off: {json}"
    );
    assert!(
        !json.contains("\"points\":"),
        "world points must be omitted"
    );
}

#[test]
fn endpts_cards_and_unknown_lists() {
    let db = load_db();
    let vanilla = "88001110";
    let json = format!(
        r#"{{
        "version": 1,
        "kind": "endpts",
        "terms": [{{"a": "life"}}],
        "other": [[1.0],[0.0],[0.0],[0.0],[0.0]],
        "decks": {{}},
        "cards": {{
            "hand": {{"{vanilla}": [0.5, 0.0, 0.0, 0.0, 0.0]}},
            "own": {{"{vanilla}": [3.0, 0.0, 0.0, 0.0, 0.0]}},
            "opp": {{"{vanilla}": [7.0, 0.0, 0.0, 0.0, 0.0]}}
        }}
    }}"#
    );
    let dir = std::env::temp_dir();
    let path = dir.join("arena-endpts-cards.json");
    std::fs::write(&path, json).unwrap();
    let table = EndptsTable::from_json_named(
        path.to_str().unwrap(),
        &std::fs::read_to_string(&path).unwrap(),
    )
    .expect("parse cards table");

    let mut st = started(&db, 1);
    // empty board, one vanilla in hand, life 20 → other * life = 20, plus 0.5
    clear_hand(&mut st, PlayerId::A);
    put_hand(&db, &mut st, PlayerId::A, vanilla);
    let p0 = table.points(&db, &st, PlayerId::A);
    assert!((p0 - 20.5).abs() < 1e-6, "hand vanilla: {p0}");

    put_field(&db, &mut st, PlayerId::A, vanilla);
    let p1 = table.points(&db, &st, PlayerId::A);
    assert!((p1 - 23.5).abs() < 1e-6, "own vanilla: {p1}");

    put_field(&db, &mut st, PlayerId::B, vanilla);
    let p2 = table.points(&db, &st, PlayerId::A);
    assert!((p2 - 30.5).abs() < 1e-6, "opp vanilla: {p2}");

    // Unknown own list uses `other`; unknown opp adds no against. started() decks are pad vanilla.
    let own_fp = fingerprint_starting(st.player(PlayerId::A));
    assert_eq!(table.list_name(&own_fp), "other");

    // Five hand-checked positions: empty, hand, own, opp, both.
    let mut st2 = started(&db, 2);
    clear_hand(&mut st2, PlayerId::A);
    assert!((table.points(&db, &st2, PlayerId::A) - 20.0).abs() < 1e-6);
    put_hand(&db, &mut st2, PlayerId::A, vanilla);
    put_hand(&db, &mut st2, PlayerId::A, vanilla);
    assert!((table.points(&db, &st2, PlayerId::A) - 21.0).abs() < 1e-6);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn endpts_load_errors_name_file_and_field() {
    let dir = std::env::temp_dir();
    let path = dir.join("arena-endpts-bad.json");
    let name = path.display().to_string();
    let write = |s: &str| std::fs::write(&path, s).unwrap();

    write(r#"{"version":2,"kind":"endpts","terms":[],"other":[[]],"decks":{}}"#);
    let e = EndptsTable::load(&path).unwrap_err();
    assert!(e.contains(&name), "{e}");
    assert!(e.contains("version"), "{e}");

    write(r#"{"version":1,"kind":"nope","terms":[],"other":[[],[],[],[],[]],"decks":{}}"#);
    let e = EndptsTable::load(&path).unwrap_err();
    assert!(e.contains(&name), "{e}");
    assert!(e.contains("kind"), "{e}");

    write(
        r#"{"version":1,"kind":"endpts","terms":[{"a":"not-a-number"}],"other":[[0],[0],[0],[0],[0]],"decks":{}}"#,
    );
    let e = EndptsTable::load(&path).unwrap_err();
    assert!(e.contains(&name), "{e}");
    assert!(
        e.contains("unknown number") || e.contains("not-a-number"),
        "{e}"
    );

    write(
        r#"{"version":1,"kind":"endpts","terms":[{"a":"life"}],"other":[[1.0],[1.0]],"decks":{}}"#,
    );
    let e = EndptsTable::load(&path).unwrap_err();
    assert!(e.contains(&name), "{e}");
    assert!(e.contains("other"), "{e}");

    write(
        r#"{"version":1,"kind":"endpts","terms":[{"a":"life"}],"other":[[1.0, 2.0],[0],[0],[0],[0]],"decks":{}}"#,
    );
    let e = EndptsTable::load(&path).unwrap_err();
    assert!(e.contains(&name), "{e}");
    assert!(e.contains("length") || e.contains("other"), "{e}");

    write(
        r#"{"version":1,"kind":"endpts","terms":[{"a":"life"}],"other":[[0],[0],[0],[0],[0]],"decks":{},"mix":{"static":[0,0,0,0,0]}}"#,
    );
    let e = EndptsTable::load(&path).unwrap_err();
    assert!(e.contains(&name), "{e}");
    assert!(e.contains("mix.value"), "{e}");

    write(
        r#"{"version":1,"kind":"endpts","terms":[{"a":"life"}],"other":[[0],[0],[0],[0],[0]],"decks":{},"mix":{"value":[1,1,1,1,1]}}"#,
    );
    let e = EndptsTable::load(&path).unwrap_err();
    assert!(e.contains(&name), "{e}");
    assert!(e.contains("mix.static"), "{e}");

    write(
        r#"{"version":1,"kind":"endpts","terms":[{"a":"life"}],"other":[[0],[0],[0],[0],[0]],"decks":{},"mix":{"value":[1,1,1,1],"static":[0,0,0,0,0]}}"#,
    );
    let e = EndptsTable::load(&path).unwrap_err();
    assert!(e.contains(&name), "{e}");
    assert!(e.contains("mix.value"), "{e}");

    let _ = std::fs::remove_file(&path);
}

#[test]
fn endpts_job_threads_match_native() {
    let db = load_db();
    let stems = meta_stems();
    let spec = CHEAP_ON;
    let spec2 = format!("{CHEAP_ON},threads=2");
    let mut n = 0u32;
    for (si, stem) in stems.iter().enumerate() {
        if n >= 40 {
            break;
        }
        let a = load_meta(stem);
        let b = load_meta(&stems[(si + 4) % stems.len()]);
        let seed = SEEDS[si % SEEDS.len()] + si as u64 * 13;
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
        while st.winner.is_none() && nact < 80 && n < 40 {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            if matches!(st.phase, Phase::Main) && legal.len() > 1 {
                let bot_seed = seed ^ 0x5a5a ^ nact as u64;
                let mut native = parse_h0(spec);
                let idx = native.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                let job_idx = drive_job(spec, &db, &st, bot_seed);
                let mut thr = parse_h0(&spec2);
                let thr_idx = thr.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                assert_eq!(idx, job_idx, "{stem} job vs native n={n}");
                assert_eq!(idx, thr_idx, "{stem} threads=2 vs native n={n}");
                n += 1;
            }
            let mut rng = policy_rng(seed ^ nact as u64);
            let i = rng.gen_range(legal.len() as u32) as usize;
            if apply(&db, &mut st, legal[i].clone()).is_err() {
                break;
            }
            nact += 1;
        }
    }
    assert_eq!(n, 40, "only {n} decisions");
}

#[test]
fn endpts_bestof_judge_contains_points() {
    let db = load_db();
    let a = load_meta("meta-abyss-aggro");
    let b = load_meta("meta-sword-rally");
    let mut st = new_game(
        &db,
        GameConfig {
            seed: 9,
            deck_a: a,
            deck_b: b,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("game");
    skip_mulligan(&db, &mut st);
    let spec = "h0:nodes=80,k=1,oopen=1,bestof=2,bestofk=2,endpts=h0-endpts-v1";
    let legal = legal_actions(&db, &st);
    let mut h = parse_h0(spec);
    let _ = h.choose(&db, &st, &legal, &mut policy_rng(9));
    let values = h.bestof_plan_values().to_vec();
    assert_eq!(values.len(), 2);
    let mut plain = parse_h0("h0:nodes=80,k=1,oopen=1,bestof=2,bestofk=2");
    let _ = plain.choose(&db, &st, &legal, &mut policy_rng(9));
    let plain_v = plain.bestof_plan_values().to_vec();
    assert_eq!(plain_v.len(), 2);
    let table = builtin_endpts();
    let pts = table.points(&db, &st, arena_engine::acting_player(&st));
    eprintln!("bestof judged with={values:?} without={plain_v:?} origin_points={pts}");
    assert!(
        values.iter().any(|v| v.is_finite()),
        "bestof with endpts produced no finite values"
    );
}

#[test]
fn endpts_sabotage() {
    let db = load_db();
    let table = no_mix_table();
    let cheap_on = cheap_endpts_spec(&no_mix_path());
    let a = load_meta("meta-forest-combo");
    let b = load_meta("meta-sword-rally");
    let mut samples = Vec::new();
    let mut judge_pos = None;
    play_random_main_states(&db, &a, &b, 3, |st, after| {
        if samples.len() < 24 {
            if let Some((me, _)) = after {
                if arena_engine::acting_player(st) != me {
                    samples.push((st.clone(), me));
                }
            }
        }
        if judge_pos.is_none()
            && matches!(st.phase, Phase::Main)
            && legal_actions(&db, st).len() > 2
        {
            judge_pos = Some((st.clone(), acting_player(st)));
        }
    });
    assert!(samples.len() >= 8, "need after-turn samples");
    let judge_pos = judge_pos.expect("bot main-phase position for bestof");

    let mut num_ok = 0u32;
    for (st, me) in &samples {
        let got = endpts_numbers(&db, st, *me);
        let want = numbers_from_encode(&db, st, *me);
        if got
            .iter()
            .zip(want.iter())
            .all(|(g, w)| (*g as f32) == (*w as f32) || (g - w).abs() < 1e-5)
        {
            num_ok += 1;
        }
    }

    let mut ov_ok = 0u32;
    for (st, me) in &samples {
        let mut off = parse_h0(CHEAP_OFF);
        let mut on = parse_h0(&cheap_on);
        let v_off = off.opponent_value(&db, st, *me);
        let v_on = on.opponent_value(&db, st, *me);
        if is_won_or_lost(v_off, off.wv) {
            if (v_on - v_off).abs() < 1e-5 {
                ov_ok += 1;
            }
        } else {
            let pts = table.points(&db, st, *me);
            if ((v_on as f64 - v_off as f64) - pts).abs() < 1e-3 {
                ov_ok += 1;
            }
        }
    }

    fn sabotage_label(opts: EndptsOpts, use_base: bool, judge: bool) -> &'static str {
        if !judge {
            "points left out of the judge"
        } else if !use_base {
            "base left out"
        } else if opts.phase_from_turn {
            "phase from state.turn (no second-player correction)"
        } else if opts.swap_followers {
            "own and opp followers swapped"
        } else if !opts.below {
            "below ignored"
        } else if !opts.against {
            "against ignored"
        } else {
            "none"
        }
    }

    let sabotages = [
        ("points left out of the judge", EndptsOpts::ALL, true, false),
        ("base left out", EndptsOpts::ALL, false, true),
        (
            "phase from state.turn (no second-player correction)",
            EndptsOpts {
                phase_from_turn: true,
                ..EndptsOpts::ALL
            },
            true,
            true,
        ),
        (
            "own and opp followers swapped",
            EndptsOpts {
                swap_followers: true,
                ..EndptsOpts::ALL
            },
            true,
            true,
        ),
        (
            "below ignored",
            EndptsOpts {
                below: false,
                ..EndptsOpts::ALL
            },
            true,
            true,
        ),
        (
            "against ignored",
            EndptsOpts {
                against: false,
                ..EndptsOpts::ALL
            },
            true,
            true,
        ),
    ];

    eprintln!("endpts sabotage (which checks fail):");
    eprintln!(
        "  baseline: numbers {num_ok}/{}  opponent_value {ov_ok}/{}",
        samples.len(),
        samples.len()
    );
    for (label, opts, use_base, judge) in sabotages {
        let mut pts_fail = 0u32;
        let mut ov_fail = 0u32;
        let mut phase_fail = 0u32;
        let mut judge_fail = 0u32;
        for (st, me) in &samples {
            let honest = table.points(&db, st, *me);
            let sabotaged = table.points_opts(&db, st, *me, opts);
            if (honest - sabotaged).abs() > 1e-6 {
                pts_fail += 1;
            }
            if opts.phase_from_turn {
                let honest_p = endpts_phase(st, *me);
                let from_turn = phase_from_t(st.turn, true);
                if honest_p != from_turn {
                    phase_fail += 1;
                }
            }
            let mut off = parse_h0(CHEAP_OFF);
            let mut on = parse_h0(&cheap_on);
            on.endpts_opts = opts;
            on.endpts_use_base = use_base;
            on.endpts_judge = judge;
            on.bind_endpts_base(&db, st, *me);
            let v_off = off.opponent_value(&db, st, *me);
            let v_on = on.opponent_value(&db, st, *me);
            let pts = table.points_opts(&db, st, *me, opts);
            if is_won_or_lost(v_off, off.wv) {
                if (v_on - v_off).abs() > 1e-5 {
                    ov_fail += 1;
                }
            } else if ((v_on as f64 - v_off as f64) - pts).abs() > 1e-3 {
                ov_fail += 1;
            }
            let _ = sabotage_label(opts, use_base, judge);
        }
        // Judge: compare bestof values with the flag off vs on, on one state.
        {
            let spec = "h0:nodes=80,k=1,oopen=1,bestof=2,bestofk=1,endpts=h0-endpts-v1";
            let mut honest = parse_h0(spec);
            let mut sab = parse_h0(spec);
            sab.endpts_opts = opts;
            sab.endpts_use_base = use_base;
            sab.endpts_judge = judge;
            let (st, _) = &judge_pos;
            let legal = legal_actions(&db, st);
            if !legal.is_empty() {
                let _ = honest.choose(&db, st, &legal, &mut policy_rng(3));
                let _ = sab.choose(&db, st, &legal, &mut policy_rng(3));
                let hv = honest.bestof_plan_values();
                let sv = sab.bestof_plan_values();
                if hv.len() == sv.len()
                    && hv.iter().zip(sv.iter()).any(|(a, b)| (a - b).abs() > 1e-4)
                {
                    judge_fail = 1;
                }
            }
        }
        let fails: Vec<&str> = [
            (pts_fail > 0).then_some("points vs honest table"),
            (ov_fail > 0).then_some("opponent_value delta"),
            (phase_fail > 0).then_some("phase vs T-correction"),
            (judge_fail > 0).then_some("bestof judge values"),
        ]
        .into_iter()
        .flatten()
        .collect();
        eprintln!(
            "  {label}: points_mismatch {pts_fail}/{} ov_fail {ov_fail} phase_fail {phase_fail} judge_diff {judge_fail} → {}",
            samples.len(),
            if fails.is_empty() {
                "no listed check failed".to_string()
            } else {
                fails.join(", ")
            }
        );
        match label {
            "points left out of the judge" => {
                assert!(judge_fail > 0, "{label}: judge still matches");
            }
            "base left out" => {
                // Base is a per-decision constant; opponent_value uses base 0, so
                // the delta check stays green. Decisions are unchanged. The
                // explain `base` field is still recorded (search subtracts 0).
                assert!(pts_fail == 0, "base sabotage must not change points()");
            }
            "phase from state.turn (no second-player correction)" => {
                assert!(
                    phase_fail > 0 || pts_fail > 0,
                    "{label}: phase still matches"
                );
            }
            "own and opp followers swapped" | "below ignored" | "against ignored" => {
                assert!(pts_fail > 0, "{label}: points still match honest table");
            }
            _ => {}
        }
    }
}

#[test]
fn endpts_timing() {
    let db = load_db();
    let a = load_meta("meta-rune-spell");
    let b = load_meta("meta-abyss-midrange");
    let full = !cfg!(debug_assertions) || std::env::var("ARENA_ENDPTS_TIMING").is_ok();
    let (spec_off, spec_on, n_want) = if full {
        (
            SERVED.to_string(),
            format!("{SERVED},endpts=h0-endpts-v1"),
            60u32,
        )
    } else {
        (
            "h0:nodes=400,k=1,depth=2,oopen=1".to_string(),
            "h0:nodes=400,k=1,depth=2,oopen=1,endpts=h0-endpts-v1".to_string(),
            20u32,
        )
    };
    let mut states = Vec::new();
    let mut seed = 21u64;
    while states.len() < n_want as usize {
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
        while st.winner.is_none() && nact < 120 && states.len() < n_want as usize {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            if matches!(st.phase, Phase::Main) && legal.len() > 2 {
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
    assert_eq!(states.len(), n_want as usize);
    let time_spec = |spec: &str| -> f64 {
        let mut ms = 0.0;
        for (i, st) in states.iter().enumerate() {
            let legal = legal_actions(&db, st);
            let mut h = parse_h0(spec);
            let t0 = Instant::now();
            let _ = h.choose(&db, st, &legal, &mut policy_rng(1000 + i as u64));
            ms += t0.elapsed().as_secs_f64() * 1000.0;
        }
        ms / states.len() as f64
    };
    let off = time_spec(&spec_off);
    let on = time_spec(&spec_on);
    let pct = if off > 0.0 {
        (on - off) / off * 100.0
    } else {
        0.0
    };
    eprintln!(
        "endpts timing (n={}, full={full}): off={off:.3} ms/dec on={on:.3} ms/dec cost={pct:.2}%",
        states.len()
    );
    if full {
        assert!(
            pct < 1.0,
            "endpts cost {pct:.2}% >= 1% (off={off:.3} on={on:.3})"
        );
    }
}

#[test]
fn endpts_mix_opponent_value() {
    let db = load_db();
    let stems = meta_stems();
    let mix_path = write_mix_table("ov", MIX_VALUE, MIX_STATIC);
    let table = EndptsTable::load(&mix_path).expect("load mix");
    let mix_spec = cheap_endpts_spec(&mix_path);
    let mut n = 0u32;
    let mut terminal = 0u32;
    let mut si = 0usize;
    let mut seed = 7u64;
    while n < 200 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 3) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(31);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if n >= 200 {
                return;
            }
            if !matches!(st.phase, Phase::Main) {
                return;
            }
            if arena_engine::acting_player(st) == me {
                return;
            }
            let mut off = parse_h0(CHEAP_OFF);
            let mut on = parse_h0(&mix_spec);
            let v_off = off.opponent_value(&db, st, me);
            let v_on = on.opponent_value(&db, st, me);
            let pts = table.points(&db, st, me);
            let phase = endpts_phase(st, me) as usize;
            let s = -(off.evaluate(&db, st, me.opponent()) as f64);
            if is_won_or_lost(v_off, off.wv) {
                terminal += 1;
                assert!(
                    (v_on - v_off).abs() < 1e-6,
                    "terminal must stay plain: off={v_off} on={v_on}"
                );
                n += 1;
            } else {
                let want = MIX_VALUE[phase] * (v_off as f64) + MIX_STATIC[phase] * s + pts;
                if want.abs() >= f64::from(off.wv) - 1e-2 {
                    assert!(
                        v_on.abs() < off.wv && !is_won_or_lost(v_on, off.wv),
                        "clamped value must stay strictly inside ±wv: on={v_on} wv={}",
                        off.wv
                    );
                } else {
                    assert!(
                        (v_on as f64 - want).abs() < 1e-3,
                        "mix {v_on} vs {want} off={v_off} s={s} pts={pts} p={phase} n={n}"
                    );
                    n += 1;
                }
            }
        });
        if seed > 50_000 {
            break;
        }
    }
    let _ = std::fs::remove_file(&mix_path);
    assert_eq!(n, 200, "collected {n} after-own-turn states");
    eprintln!("mix opponent_value: {n} states, {terminal} terminal/won/lost");
}

#[test]
fn endpts_mix_identity_decisions() {
    let db = load_db();
    let stems = meta_stems();
    let mix_path = write_mix_table("id", [1.0; 5], [0.0; 5]);
    let mix_spec = dec_endpts_spec(&mix_path);
    let plain_spec = dec_endpts_spec(&no_mix_path());
    let mut compared = 0u32;
    let mut mismatch = 0u32;
    for (si, stem) in stems.iter().enumerate() {
        if compared >= 40 {
            break;
        }
        let meta = load_meta(stem);
        let opp = load_meta(&stems[(si + 7) % stems.len()]);
        for meta_second in [false, true] {
            if compared >= 40 {
                break;
            }
            let (deck_a, deck_b, me) = if meta_second {
                (opp.as_slice(), meta.as_slice(), PlayerId::B)
            } else {
                (meta.as_slice(), opp.as_slice(), PlayerId::A)
            };
            for &seed in &SEEDS {
                if compared >= 40 {
                    break;
                }
                let Ok(mut st) = new_game(
                    &db,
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
                skip_mulligan(&db, &mut st);
                let mut nact = 0u32;
                while st.winner.is_none() && nact < 200 && compared < 40 {
                    if st.player(me).turns_taken > 8 && st.active != me {
                        break;
                    }
                    let legal = legal_actions(&db, &st);
                    if legal.is_empty() {
                        break;
                    }
                    let bot_turn = arena_engine::acting_player(&st) == me
                        && matches!(st.phase, Phase::Main)
                        && st.player(me).turns_taken >= 1
                        && st.player(me).turns_taken <= 8;
                    if bot_turn && legal.len() > 1 {
                        let bot_seed = seed ^ 0xC0FFEE ^ nact as u64;
                        let mut plain = parse_h0(&plain_spec);
                        let plain_idx = plain.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                        let mut mix = parse_h0(&mix_spec);
                        mix.arm_explain();
                        let mix_idx = mix.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                        let rec = mix.take_explain().expect("mix explain");
                        if rec.path == arena_engine::ChoosePath::Search {
                            for c in rec.candidates.iter() {
                                for w in c.worlds.iter().filter(|w| !w.skipped) {
                                    if w.points.is_some() {
                                        // Identity mix has static[p] = 0 and no cut, so
                                        // the engine skips the static leaf.
                                        assert!(
                                            w.r#static.is_none(),
                                            "identity mix must skip static"
                                        );
                                    }
                                }
                            }
                        }
                        compared += 1;
                        if plain_idx != mix_idx {
                            mismatch += 1;
                        }
                    }
                    let idx = {
                        let mut rng = policy_rng(seed ^ 0x111 ^ nact as u64);
                        rng.gen_range(legal.len() as u32) as usize
                    };
                    if apply(&db, &mut st, legal[idx].clone()).is_err() {
                        break;
                    }
                    nact += 1;
                }
            }
        }
    }
    let _ = std::fs::remove_file(&mix_path);
    eprintln!("mix identity decisions: compared={compared} mismatch={mismatch}");
    assert!(compared >= 40, "too few decisions: {compared}");
    assert_eq!(
        mismatch, 0,
        "identity mix changed {mismatch}/{compared} actions"
    );
}

#[test]
fn endpts_mix_sabotage() {
    let db = load_db();
    let mix_path = write_mix_table("sab", MIX_VALUE, MIX_STATIC);
    let table = EndptsTable::load(&mix_path).expect("load mix");
    let mix_spec = cheap_endpts_spec(&mix_path);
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
        let s = -(off.evaluate(&db, st, me.opponent()) as f64);
        let want = MIX_VALUE[phase] * (v_off as f64) + MIX_STATIC[phase] * s + pts;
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

    let sabotages = [
        (
            "static from the bot's own side",
            EndptsOpts {
                mix_own_side: true,
                ..EndptsOpts::ALL
            },
        ),
        (
            "sign not turned",
            EndptsOpts {
                mix_no_sign: true,
                ..EndptsOpts::ALL
            },
        ),
        (
            "phase ignored",
            EndptsOpts {
                mix_ignore_phase: true,
                ..EndptsOpts::ALL
            },
        ),
    ];

    eprintln!("mix sabotage (which checks fail):");
    eprintln!("  baseline: mix formula {base_ok}/{}", samples.len());
    let mut any_fail = false;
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
        if fail > 0 {
            any_fail = true;
        }
        assert!(fail > 0, "{label}: mix formula still matches");
    }
    let _ = std::fs::remove_file(&mix_path);
    assert!(any_fail);
}

#[test]
fn endpts_mix_timing() {
    let db = load_db();
    let a = load_meta("meta-rune-spell");
    let b = load_meta("meta-abyss-midrange");
    let mix_path = write_mix_table("time", MIX_VALUE, MIX_STATIC);
    let full = !cfg!(debug_assertions) || std::env::var("ARENA_ENDPTS_TIMING").is_ok();
    let (spec_off, spec_on, n_want) = if full {
        (
            format!("{SERVED},endpts=h0-endpts-v1"),
            format!("{SERVED},endpts={}", mix_path.display()),
            60u32,
        )
    } else {
        (
            "h0:nodes=400,k=1,depth=2,oopen=1,endpts=h0-endpts-v1".to_string(),
            format!(
                "h0:nodes=400,k=1,depth=2,oopen=1,endpts={}",
                mix_path.display()
            ),
            20u32,
        )
    };
    let mut states = Vec::new();
    let mut seed = 21u64;
    while states.len() < n_want as usize {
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
        while st.winner.is_none() && nact < 120 && states.len() < n_want as usize {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            if matches!(st.phase, Phase::Main) && legal.len() > 2 {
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
    assert_eq!(states.len(), n_want as usize);
    let time_spec = |spec: &str| -> f64 {
        let mut ms = 0.0;
        for (i, st) in states.iter().enumerate() {
            let legal = legal_actions(&db, st);
            let mut h = parse_h0(spec);
            let t0 = Instant::now();
            let _ = h.choose(&db, st, &legal, &mut policy_rng(1000 + i as u64));
            ms += t0.elapsed().as_secs_f64() * 1000.0;
        }
        ms / states.len() as f64
    };
    let off = time_spec(&spec_off);
    let on = time_spec(&spec_on);
    let pct = if off > 0.0 {
        (on - off) / off * 100.0
    } else {
        0.0
    };
    eprintln!(
        "endpts mix timing (n={}, full={full}): without={off:.3} ms/dec mix={on:.3} ms/dec cost={pct:.2}%",
        states.len()
    );
    let _ = std::fs::remove_file(&mix_path);
    if full {
        assert!(
            pct < 3.0,
            "mix cost {pct:.2}% >= 3% (without={off:.3} mix={on:.3})"
        );
    }
}

/// Replay `pv` while the bot is still to act. Returns the number of own
/// actions applied (including `end_turn`) and the state at the opponent-reply
/// entry — the same world as the search when `info=all`.
fn replay_own_turn(
    db: &CardDb,
    start: &arena_engine::State,
    me: PlayerId,
    pv: &[arena_engine::NeutralAction],
) -> Option<(u32, arena_engine::State)> {
    let mut s = start.clone();
    let mut n = 0u32;
    for neu in pv {
        if acting_player(&s) != me || matches!(s.phase, Phase::Terminal) {
            break;
        }
        if apply_neutral(db, &mut s, neu).is_err() {
            return None;
        }
        n += 1;
    }
    Some((n, s))
}

#[test]
fn endpts_world_points_match_pv_line() {
    let db = load_db();
    let stems = meta_stems();
    let mix_path = write_mix_table("pv", MIX_VALUE, MIX_STATIC);
    let table = EndptsTable::load(&mix_path).expect("load mix");
    const WBASE: u64 = 1;
    let spec = format!(
        "h0:nodes=400,k=1,oopen=1,tt=0,info=all,wbase={WBASE},endpts={}",
        mix_path.display()
    );
    let mut lines = 0u32;
    let mut pts_ok = 0u32;
    let mut static_ok = 0u32;
    let mut games = 0u32;
    for (si, stem) in stems.iter().enumerate() {
        if lines >= 300 {
            break;
        }
        let meta = load_meta(stem);
        let opp = load_meta(&stems[(si + 7) % stems.len()]);
        for meta_second in [false, true] {
            if lines >= 300 {
                break;
            }
            let (deck_a, deck_b, me) = if meta_second {
                (opp.as_slice(), meta.as_slice(), PlayerId::B)
            } else {
                (meta.as_slice(), opp.as_slice(), PlayerId::A)
            };
            for &seed in &SEEDS {
                if lines >= 300 {
                    break;
                }
                let Ok(mut st) = new_game(
                    &db,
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
                skip_mulligan(&db, &mut st);
                games += 1;
                let mut nact = 0u32;
                while st.winner.is_none() && nact < 200 && lines < 300 {
                    if st.player(me).turns_taken > 8 && st.active != me {
                        break;
                    }
                    let legal = legal_actions(&db, &st);
                    if legal.is_empty() {
                        break;
                    }
                    let bot_turn = arena_engine::acting_player(&st) == me
                        && matches!(st.phase, Phase::Main)
                        && st.player(me).turns_taken >= 1
                        && st.player(me).turns_taken <= 8;
                    if bot_turn && legal.len() > 1 {
                        let bot_seed = seed ^ 0xC0FFEE ^ nact as u64;
                        let mut on = parse_h0(&spec);
                        on.arm_explain();
                        let _ = on.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                        let rec = on.take_explain().expect("explain");
                        if rec.path == arena_engine::ChoosePath::Search {
                            let base = rec.endpts.as_ref().map(|e| e.base).unwrap_or(0.0);
                            for c in rec.candidates.iter() {
                                for w in c.worlds.iter().filter(|w| !w.skipped) {
                                    if w.end != Some(PvEnd::OppReply)
                                        && w.end != Some(PvEnd::OppOpen)
                                    {
                                        continue;
                                    }
                                    let mut seed_rng = Xoshiro256ss::from_seed(WBASE);
                                    let wseed = (0..=w.r).fold(0u64, |_, _| seed_rng.next_u64());
                                    let world = determinize_block(
                                        &st,
                                        me,
                                        wseed,
                                        0,
                                        w.r,
                                        arena_engine::policy::Info::All,
                                        None,
                                        false,
                                        None,
                                    );
                                    let Some((n_own, end)) =
                                        replay_own_turn(&db, &world, me, &w.pv)
                                    else {
                                        continue;
                                    };
                                    if n_own < 2 {
                                        continue;
                                    }
                                    if acting_player(&end) == me {
                                        continue;
                                    }
                                    lines += 1;
                                    let pts = table.points(&db, &end, me);
                                    if w.points.is_some_and(|d| (d + base - pts).abs() < 1e-3) {
                                        pts_ok += 1;
                                    }
                                    let want_s =
                                        on.endpts_static_with_vocab_origin(&db, &world, &end, me);
                                    match (w.r#static, want_s) {
                                        (Some(got), Some(want)) if (got - want).abs() < 1e-3 => {
                                            static_ok += 1;
                                        }
                                        (None, None) => static_ok += 1,
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    let idx = {
                        let mut rng = policy_rng(seed ^ 0x111 ^ nact as u64);
                        rng.gen_range(legal.len() as u32) as usize
                    };
                    if apply(&db, &mut st, legal[idx].clone()).is_err() {
                        break;
                    }
                    nact += 1;
                }
            }
        }
    }
    let _ = std::fs::remove_file(&mix_path);
    eprintln!(
        "endpts pv-line identity: lines={lines} games={games} points_ok={pts_ok} static_ok={static_ok}"
    );
    assert!(lines >= 300, "too few recorded lines: {lines}");
    assert_eq!(
        pts_ok, lines,
        "world.points is not the PV line: {pts_ok}/{lines}"
    );
    assert_eq!(
        static_ok, lines,
        "world.static is not the PV line: {static_ok}/{lines}"
    );
}

fn clamp_open_wv_ref(v: f32, wv: f32) -> f32 {
    let hi = wv.next_down();
    let lo = (-wv).next_up();
    v.clamp(lo, hi)
}

fn mix_static_wrap(h: &H0, db: &CardDb, st: &arena_engine::State, me: PlayerId, sw: f64) -> f32 {
    let table = h.endpts.as_ref().expect("endpts");
    let pts = table.points(db, st, me);
    let s = h.endpts_static(db, st, me).expect("mix static");
    clamp_open_wv_ref((sw * s + pts) as f32, h.wv)
}

fn finished_own_lines(s: &arena_engine::policy::SearchStats) -> u64 {
    s.opp_leaves + s.endpts_static_leaves
}

/// (a) `value` 0 in phase 3 only: those positions skip the modelled reply;
/// other phases match a table that still replies.
#[test]
fn endpts_mix_zero_skips_reply_in_phase3() {
    let db = load_db();
    let stems = meta_stems();
    let skip_path = write_mix_table("p3z", [1.0, 1.0, 1.0, 0.0, 1.0], MIX_STATIC);
    let full_path = write_mix_table("p3f", [1.0; 5], MIX_STATIC);
    let skip_spec = format!(
        "h0:nodes=150,k=1,oopen=1,tt=0,info=all,olethal=0,endpts={}",
        skip_path.display()
    );
    let full_spec = format!(
        "h0:nodes=150,k=1,oopen=1,tt=0,info=all,olethal=0,endpts={}",
        full_path.display()
    );
    let mut n_p3 = 0u32;
    let mut n_other = 0u32;
    let mut si = 0usize;
    let mut seed = 9u64;
    while n_p3 < 20 || n_other < 20 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 5) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(17);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            let Some((me, _)) = after else { return };
            if arena_engine::acting_player(st) == me {
                return;
            }
            if !matches!(st.phase, Phase::Main) {
                return;
            }
            let phase = endpts_phase(st, me) as usize;
            if phase == 3 {
                if n_p3 >= 20 {
                    return;
                }
                let mut skip = parse_h0(&skip_spec);
                skip.reset_stats();
                let v = skip.opponent_value(&db, st, me);
                assert_eq!(
                    skip.stats.endpts_static_leaves, 1,
                    "phase 3 should score a static leaf"
                );
                assert_eq!(skip.stats.opp_leaves, 0, "phase 3 must not run the reply");
                assert_eq!(skip.stats.opp_open_replies, 0);
                assert_eq!(skip.stats.opp_next_checks, 0);
                assert_eq!(skip.stats.nodes, 0, "phase 3 spends no reply nodes");
                let want = mix_static_wrap(&skip, &db, st, me, MIX_STATIC[3]);
                assert!(
                    (v - want).abs() < 1e-3,
                    "phase 3 wrap {v} vs {want} n={n_p3}"
                );
                n_p3 += 1;
            } else {
                if n_other >= 20 {
                    return;
                }
                let mut skip = parse_h0(&skip_spec);
                let mut full = parse_h0(&full_spec);
                skip.reset_stats();
                full.reset_stats();
                let v_skip = skip.opponent_value(&db, st, me);
                let v_full = full.opponent_value(&db, st, me);
                assert_eq!(
                    skip.stats.endpts_static_leaves, 0,
                    "phase {phase} must still run the reply"
                );
                assert!(
                    (v_skip - v_full).abs() < 1e-5,
                    "phase {phase}: skip {v_skip} vs full {v_full}"
                );
                n_other += 1;
            }
        });
        if seed > 80_000 {
            break;
        }
    }
    let _ = std::fs::remove_file(&skip_path);
    let _ = std::fs::remove_file(&full_path);
    assert!(n_p3 >= 20, "too few phase-3 states: {n_p3}");
    assert!(n_other >= 20, "too few other-phase states: {n_other}");
    eprintln!("mix-zero phase3 skip: p3={n_p3} other={n_other}");
}

/// Finished skip lines are recorded as `PvEnd::Static`.
#[test]
fn endpts_mix_zero_pv_end_static() {
    let db = load_db();
    let mix_path = write_mix_table("pve", [0.0; 5], MIX_STATIC);
    let spec = format!(
        "h0:nodes=400,k=1,oopen=1,tt=0,info=all,endpts={}",
        mix_path.display()
    );
    let a = load_meta("meta-rune-spell");
    let b = load_meta("meta-abyss-midrange");
    let mut n_static = 0u32;
    let mut n_reply = 0u32;
    let mut n_lethal = 0u32;
    let mut seed = 41u64;
    while n_static + n_reply + n_lethal == 0 && seed < 200 {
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
        while st.winner.is_none() && nact < 80 {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            let me = acting_player(&st);
            if matches!(st.phase, Phase::Main) && legal.len() > 1 && st.player(me).turns_taken >= 2
            {
                let mut on = parse_h0(&spec);
                on.arm_explain();
                let _ = on.choose(&db, &st, &legal, &mut policy_rng(seed ^ nact as u64));
                let rec = on.take_explain().expect("explain");
                for c in rec.candidates.iter() {
                    for w in c.worlds.iter().filter(|w| !w.skipped) {
                        match w.end {
                            Some(PvEnd::Static) => n_static += 1,
                            Some(PvEnd::OppReply) | Some(PvEnd::OppOpen) => n_reply += 1,
                            Some(PvEnd::OppLethal) | Some(PvEnd::OppSolver) => n_lethal += 1,
                            _ => {}
                        }
                    }
                }
                if n_static + n_reply + n_lethal > 0 {
                    break;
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
    let _ = std::fs::remove_file(&mix_path);
    eprintln!("mix-zero pv end: static={n_static} reply={n_reply} lethal={n_lethal}");
    assert!(n_static > 0, "expected PvEnd::Static worlds");
    assert_eq!(n_reply, 0, "mix value 0 must not end opp_reply/opp_open");
}

/// (b) After an own turn with no opponent lethal, `opponent_value` is
/// `static[p] * s + points` when `mix.value` is 0.
#[test]
fn endpts_mix_zero_opponent_value_is_static() {
    let db = load_db();
    let stems = meta_stems();
    let mix_path = write_mix_table("zov", [0.0; 5], MIX_STATIC);
    let spec = cheap_endpts_spec(&mix_path);
    let mut n = 0u32;
    let mut si = 0usize;
    let mut seed = 13u64;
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
            if arena_engine::acting_player(st) == me || !matches!(st.phase, Phase::Main) {
                return;
            }
            let mut on = parse_h0(&spec);
            on.reset_stats();
            let v = on.opponent_value(&db, st, me);
            if on.stats.opp_lethal_found > 0 || is_won_or_lost(v, on.wv) {
                return;
            }
            let phase = endpts_phase(st, me) as usize;
            let want = mix_static_wrap(&on, &db, st, me, MIX_STATIC[phase]);
            assert!(
                (v - want).abs() < 1e-3,
                "mix-zero {v} vs {want} p={phase} n={n}"
            );
            assert_eq!(on.stats.endpts_static_leaves, 1);
            n += 1;
        });
        if seed > 80_000 {
            break;
        }
    }
    let _ = std::fs::remove_file(&mix_path);
    assert_eq!(n, 100, "collected {n} non-lethal after-own-turn states");
}

/// (c) Opponent lethal still returns the lost value when mix value is 0.
#[test]
fn endpts_mix_zero_lethal_still_lost() {
    let db = load_db();
    let stems = meta_stems();
    let mix_path = write_mix_table("zl", [0.0; 5], MIX_STATIC);
    let spec = cheap_endpts_spec(&mix_path);
    let mut found = false;
    let mut si = 0usize;
    let mut seed = 19u64;
    'outer: while seed < 200_000 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 6) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(29);
        play_random_main_states(&db, &a, &b, seed, |st, after| {
            if found {
                return;
            }
            let Some((me, _)) = after else { return };
            if arena_engine::acting_player(st) == me || !matches!(st.phase, Phase::Main) {
                return;
            }
            let mut on = parse_h0(&spec);
            on.reset_stats();
            let v = on.opponent_value(&db, st, me);
            if on.stats.opp_lethal_found == 0 {
                return;
            }
            assert!(
                (v + on.wv).abs() < 1e-6,
                "lethal must stay lost: v={v} wv={}",
                on.wv
            );
            assert_eq!(on.stats.endpts_static_leaves, 0);
            found = true;
        });
        if found {
            break 'outer;
        }
    }
    let _ = std::fs::remove_file(&mix_path);
    assert!(found, "no opponent-lethal after-own-turn state found");
}

/// (d) Skipping the reply at the same `nodes` finishes at least 3× as many
/// own lines. 40 middle-game decisions, `nodes=8000,k=2`.
#[test]
fn endpts_mix_zero_more_own_lines() {
    let db = load_db();
    let a = load_meta("meta-rune-spell");
    let b = load_meta("meta-abyss-midrange");
    let reply_path = write_mix_table("lnr", [1.0; 5], MIX_STATIC);
    let skip_path = write_mix_table("lns", [0.0; 5], MIX_STATIC);
    let reply_spec = format!(
        "h0:nodes=8000,k=2,oopen=1,tt=0,info=all,endpts={}",
        reply_path.display()
    );
    let skip_spec = format!(
        "h0:nodes=8000,k=2,oopen=1,tt=0,info=all,endpts={}",
        skip_path.display()
    );
    let mut states = Vec::new();
    let mut seed = 33u64;
    while states.len() < 40 {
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
        while st.winner.is_none() && nact < 160 && states.len() < 40 {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            if matches!(st.phase, Phase::Main) && legal.len() > 2 && st.turn >= 6 && st.turn <= 12 {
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
    let run = |spec: &str| -> (f64, f64, u64) {
        let mut lines = 0u64;
        let mut decisions = 0u64;
        let mut ms = 0.0;
        for (i, st) in states.iter().enumerate() {
            let legal = legal_actions(&db, st);
            let mut h = parse_h0(spec);
            let t0 = Instant::now();
            let _ = h.choose(&db, st, &legal, &mut policy_rng(2000 + i as u64));
            ms += t0.elapsed().as_secs_f64() * 1000.0;
            lines += finished_own_lines(&h.stats);
            decisions += h.stats.decisions.max(1);
        }
        (
            lines as f64 / decisions as f64,
            ms / states.len() as f64,
            lines,
        )
    };
    let (reply_per, reply_ms, reply_lines) = run(&reply_spec);
    let (skip_per, skip_ms, skip_lines) = run(&skip_spec);
    let _ = std::fs::remove_file(&reply_path);
    let _ = std::fs::remove_file(&skip_path);
    eprintln!(
        "mix-zero own lines (n=40, nodes=8000,k=2): reply={reply_per:.2}/dec ({reply_ms:.1} ms/dec, {reply_lines} lines) skip={skip_per:.2}/dec ({skip_ms:.1} ms/dec, {skip_lines} lines) ratio={:.2}",
        skip_per / reply_per.max(1e-9)
    );
    assert!(
        skip_per >= 3.0 * reply_per,
        "skip {skip_per:.2} lines/dec is not 3× reply {reply_per:.2}"
    );
}

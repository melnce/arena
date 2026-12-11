//! Wall-time measurement for `docs/research/h0-bestof-2026-12.md` (run with `--ignored`).

use std::io::Write;
use std::time::Instant;

use arena_engine::{
    new_game, policy_rng, AnyPolicy, First, GameConfig, Phase, PlayerId, Policy, H0,
};

mod common;
use common::*;

const M_PRIME: &str = "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=h0-value-v106,mull=leaf,mulls=256,osteps=12";

fn turn_starts(db: &arena_engine::CardDb, n: usize) -> Vec<(arena_engine::State, u64)> {
    let decks = load_pinned_corpus_decks_sorted(db);
    let mut out = Vec::new();
    let mut seed = 100u64;
    let mut list_ix = 0usize;
    while out.len() < n {
        let da = &decks[list_ix % decks.len()];
        let dbk = &decks[(list_ix + 3) % decks.len()];
        list_ix += 1;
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
            seed += 1;
            continue;
        };
        let mut rng = policy_rng(seed);
        while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
            if state.turn >= 3 && state.active == PlayerId::A && matches!(state.phase, Phase::Main)
            {
                out.push((state.clone(), seed.wrapping_add(state.step_counter)));
                if out.len() >= n {
                    break;
                }
            }
            let legal = arena_engine::legal_actions(db, &state);
            if legal.is_empty() {
                break;
            }
            let idx = rng.gen_range(legal.len() as u32) as usize;
            let _ = arena_engine::apply(db, &mut state, legal[idx].clone());
        }
        seed += 1;
    }
    out
}

fn play_one_turn(h0: &mut H0, db: &arena_engine::CardDb, state: &arena_engine::State, seed: u64) {
    let me = state.active;
    let mut st = state.clone();
    let mut rng = policy_rng(seed);
    let turn = st.turn;
    h0.reset_stats();
    while st.turn == turn
        && st.winner.is_none()
        && matches!(st.phase, Phase::Main | Phase::Combat | Phase::Choice { .. })
    {
        let legal = arena_engine::legal_actions(db, &st);
        if legal.is_empty() {
            break;
        }
        if arena_engine::acting_player(&st) != me {
            let _ = arena_engine::apply(db, &mut st, legal[0].clone());
            continue;
        }
        let idx = h0.choose(db, &st, &legal, &mut rng);
        let idx = idx.min(legal.len().saturating_sub(1));
        if arena_engine::apply(db, &mut st, legal[idx].clone()).is_err() {
            break;
        }
    }
}

#[test]
#[ignore]
fn write_h0_bestof_measurement_doc() {
    let db = load_db();
    let starts = turn_starts(&db, 40);
    let base_spec = format!("{M_PRIME},mull={}", mulligan_v1_path());
    let specs = [
        ("M'", base_spec.clone()),
        ("M'+bestof=2", format!("{base_spec},bestof=2")),
        ("M'+bestof=3", format!("{base_spec},bestof=3")),
    ];
    let mut rows = Vec::new();
    for (label, spec) in &specs {
        let mut h = match AnyPolicy::parse_spec(spec) {
            Ok(AnyPolicy::H0(h)) => h,
            e => panic!("{spec}: {e:?}"),
        };
        let mut wall = 0f64;
        let mut stats = arena_engine::policy::SearchStats::default();
        for (st, seed) in &starts {
            let t0 = Instant::now();
            play_one_turn(&mut h, &db, st, *seed);
            wall += t0.elapsed().as_secs_f64();
            stats.add(&h.stats);
            h.reset_stats();
        }
        rows.push((label, wall / starts.len() as f64, stats));
    }
    let ratio_2 = rows[1].1 / rows[0].1;
    let ratio_3 = rows[2].1 / rows[0].1;
    let md_path = repo_root().join("docs/research/h0-bestof-2026-12.md");
    let mut f = std::fs::File::create(&md_path).unwrap();
    writeln!(f, "# H0 best-of turn planning (2026-12)\n").unwrap();
    writeln!(
        f,
        "40 A-main turn starts, `threads=1`, spec M' from brief.\n"
    )
    .unwrap();
    writeln!(
        f,
        "| spec | wall s/turn | vs M' | plans | followed | diverge | replan | kept≠0 | 1st≠ | judge |"
    )
    .unwrap();
    writeln!(f, "|------|-------------|-------|-------|----------|---------|--------|--------|------|-------|").unwrap();
    for (label, t, s) in &rows {
        writeln!(
            f,
            "| {label} | {t:.3} | {} | {} | {} | {} | {} | {} | {} | {} |",
            if (*label).starts_with("M'") && !label.contains("bestof") {
                "1.00".to_string()
            } else if label.contains("bestof=2") {
                format!("{ratio_2:.2}")
            } else {
                format!("{ratio_3:.2}")
            },
            s.bestof_plans,
            s.bestof_steps_followed,
            s.bestof_divergences,
            s.bestof_replans,
            s.bestof_kept_not_zero,
            s.bestof_first_actions_differ,
            s.bestof_judge_calls,
        )
        .unwrap();
    }
    eprintln!("wrote {}", md_path.display());
}

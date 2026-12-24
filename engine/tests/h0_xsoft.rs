//! H0 `xsoft=<margin>`: expert rules as a preference the search may break.

use arena_engine::{
    acting_player, action_plays_thestae, apply, filter_cand_xrules, keep1_applies, legal_actions,
    mark_cand_xrules, new_game, play_game, policy_rng, thestae1_applies, xsoft_resolve, Action,
    AnyPolicy, CardDb, ChoosePath, End, First, GameConfig, H0Job, JobStep, PlayerId, Policy,
    XRules, XRulesMark, H0,
};

mod common;
use common::{
    clear_hand, deck_ready, give_pp, load_db, load_deck_file, put_field, put_hand,
    skip_to_player_turn, started,
};

const THESTAE_STR: &str = "10714110";
const CHEAP: &str = "88001110";
const FOREST: &str = "oracle/decks/meta-forest-combo.json";
const XR: &str = "thestae1+pp4+keep1+combo3";
const CHEAP_SPEC: &str = "h0:value=v0,nodes=16,k=1,threads=1";
const CHEAP_HARD: &str = "h0:value=v0,nodes=16,k=1,threads=1,xrules=thestae1+pp4+keep1+combo3";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn all_idx_legal(legal: &[Action]) -> Vec<usize> {
    (0..legal.len()).collect()
}

fn setup_thestae() -> (CardDb, arena_engine::State, PlayerId) {
    let db = load_db();
    let mut st = started(&db, 7);
    let me = PlayerId::A;
    skip_to_player_turn(&db, &mut st, me, 4);
    clear_hand(&mut st, me);
    put_hand(&db, &mut st, me, THESTAE_STR);
    put_hand(&db, &mut st, me, CHEAP);
    give_pp(&mut st, me, 4, 4);
    st.player_mut(me).ep = 2;
    (db, st, me)
}

fn drive_job(db: &CardDb, st: &arena_engine::State, spec: &str, seed: u64) -> usize {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).expect("job start");
    loop {
        match step {
            JobStep::Done { index, .. } => break index as usize,
            JobStep::Kill { roll: false } => {
                let out = arena_engine::kill_det(db, st, spec, seed).expect("kill_det");
                step = job.provide_kill_det(db, out).expect("provide_kill_det");
            }
            JobStep::Kill { roll: true } | JobStep::AwaitRoll => {
                let out = arena_engine::kill_roll(db, st, spec, seed).expect("kill_roll");
                step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
            }
            JobStep::Worlds { budgets } => {
                let mut outs = Vec::new();
                for (r, budget) in budgets.iter().enumerate() {
                    outs.push(arena_engine::world(db, st, spec, seed, r, *budget).expect("world"));
                }
                step = job.finish(db, &outs).expect("finish");
            }
            JobStep::Tasks { .. } => panic!("unexpected plans tasks step"),
        }
    }
}

fn choose_idx(spec: &str, db: &CardDb, st: &arena_engine::State, seed: u64) -> usize {
    let legal = legal_actions(db, st);
    let mut h = parse_h0(spec);
    let mut rng = policy_rng(seed);
    h.choose(db, st, &legal, &mut rng)
}

fn quantile(xs: &[f32], p: f32) -> Option<f32> {
    if xs.is_empty() {
        return None;
    }
    let mut v = xs.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let i = ((v.len() as f32 - 1.0) * p).round() as usize;
    Some(v[i.min(v.len() - 1)])
}

#[test]
fn xsoft_parses_and_round_trips() {
    let h = parse_h0("h0:xsoft=3");
    assert_eq!(h.xsoft, Some(3.0));
    assert_eq!(AnyPolicy::H0(h).spec(), "h0:xsoft=3");
    let h = parse_h0("h0:xrules=thestae1,xsoft=8");
    assert_eq!(h.xsoft, Some(8.0));
    assert_eq!(AnyPolicy::H0(h).spec(), "h0:xrules=thestae1,xsoft=8");
    assert!(parse_h0("h0").xsoft.is_none());
    let err = AnyPolicy::parse_spec("h0:xsoft=nan").unwrap_err();
    assert!(err.contains("bad xsoft"), "{err}");
    let err = AnyPolicy::parse_spec("h0:xsoft=inf").unwrap_err();
    assert!(err.contains("bad xsoft"), "{err}");
    let err = AnyPolicy::parse_spec("h0:xsoft=x").unwrap_err();
    assert!(err.contains("bad xsoft"), "{err}");
}

#[test]
fn xsoft_resolve_inside_outside_and_fallback() {
    let marked = XRulesMark {
        thestae1: true,
        ..XRulesMark::default()
    };
    let unmarked = XRulesMark::default();

    let inside = xsoft_resolve((0, 5.0), Some((1, 3.0)), marked, 3.0);
    assert_eq!(inside.pick_j, 1, "gap 2 is not > margin 3");
    assert!(!inside.override_);
    assert_eq!(inside.gap, Some(2.0));
    assert!(!inside.all_marked);

    let outside = xsoft_resolve((0, 12.0), Some((1, 3.0)), marked, 8.0);
    assert_eq!(outside.pick_j, 0, "gap 9 is > margin 8");
    assert!(outside.override_);
    assert_eq!(outside.gap, Some(9.0));

    let eq_margin = xsoft_resolve((0, 11.0), Some((1, 3.0)), marked, 8.0);
    assert_eq!(eq_margin.pick_j, 1, "gap == margin does not override");
    assert!(!eq_margin.override_);

    let fallback = xsoft_resolve((0, 4.0), None, marked, 3.0);
    assert_eq!(fallback.pick_j, 0);
    assert!(!fallback.override_);
    assert!(fallback.all_marked);
    assert!(fallback.gap.is_none());

    let unmarked_best = xsoft_resolve((1, 10.0), Some((1, 10.0)), unmarked, 0.0);
    assert_eq!(unmarked_best.pick_j, 1);
    assert!(!unmarked_best.override_);
    assert!(unmarked_best.gap.is_none());
}

#[test]
fn xsoft_absent_is_hard_filter_identity() {
    let (db, st, me) = setup_thestae();
    let legal = legal_actions(&db, &st);
    assert!(thestae1_applies(&st, me, &legal));
    let spec_hard = "h0:value=v0,nodes=8,k=1,xrules=thestae1";
    for threads in [1u32, 4, 8] {
        let spec = format!("{spec_hard},threads={threads}");
        let native = choose_idx(&spec, &db, &st, 1);
        assert!(
            !action_plays_thestae(&st, me, &legal[native]),
            "hard filter played Thestae threads={threads}"
        );
        let job = drive_job(&db, &st, &spec, 1);
        assert_eq!(job, native, "job vs native threads={threads}");
    }
}

#[test]
fn xsoft_without_xrules_matches_plain() {
    let (db, st, _) = setup_thestae();
    let plain = "h0:value=v0,nodes=8,k=1,alloc=world,threads=1";
    let soft = format!("{plain},xsoft=3");
    for seed in 1u64..=8 {
        let a = choose_idx(plain, &db, &st, seed);
        let b = choose_idx(&soft, &db, &st, seed);
        assert_eq!(a, b, "xsoft without xrules seed={seed}");
        assert_eq!(drive_job(&db, &st, &soft, seed), a, "job seed={seed}");
    }
}

#[test]
fn constructed_margin_and_override_counts() {
    let (db, st, me) = setup_thestae();
    let legal = legal_actions(&db, &st);
    assert!(thestae1_applies(&st, me, &legal));
    let xrules = XRules::parse("thestae1").unwrap();
    let cand = all_idx_legal(&legal);
    let marks = mark_cand_xrules(&st, me, xrules, &legal, &cand);
    assert!(marks.iter().any(|m| m.thestae1));
    assert!(marks.iter().any(|m| !m.any()));

    let spec0 = "h0:value=v0,nodes=32,k=1,threads=1,xrules=thestae1,xsoft=0";
    let spec_huge = "h0:value=v0,nodes=32,k=1,threads=1,xrules=thestae1,xsoft=10000";
    let mut h0 = parse_h0(spec0);
    h0.arm_explain();
    let mut rng = policy_rng(1);
    let idx0 = h0.choose(&db, &st, &legal, &mut rng);
    let rec = h0.take_explain().expect("explain");
    let xs = rec.xsoft.expect("xsoft explain");
    if let (Some(gap), Some(_)) = (xs.gap, xs.best_ok_index) {
        if gap > 0.0 {
            assert!(
                action_plays_thestae(&st, me, &legal[idx0]) || xs.r#override,
                "xsoft=0 should take marked best when it is strictly ahead"
            );
            if xs.r#override {
                assert!(h0.stats.xsoft_override_thestae1 >= 1);
                assert!(h0.stats.xsoft_marked_best_thestae1 >= 1);
            }
        }
    }

    let mut huge = parse_h0(spec_huge);
    huge.arm_explain();
    let mut rng = policy_rng(1);
    let idx_huge = huge.choose(&db, &st, &legal, &mut rng);
    assert!(
        !action_plays_thestae(&st, me, &legal[idx_huge]),
        "huge margin must not play marked Thestae when an unmarked cand exists"
    );
    assert_eq!(huge.stats.xsoft_override_thestae1, 0);
}

#[test]
fn all_candidates_marked_falls_back() {
    let (db, st, me) = setup_thestae();
    let legal = legal_actions(&db, &st);
    let thestae: Vec<usize> = legal
        .iter()
        .enumerate()
        .filter(|(_, a)| action_plays_thestae(&st, me, a))
        .map(|(i, _)| i)
        .collect();
    assert!(!thestae.is_empty());
    let xrules = XRules::parse("thestae1").unwrap();
    let marks = mark_cand_xrules(&st, me, xrules, &legal, &thestae);
    assert!(marks.iter().all(|m| m.thestae1));
    let filtered = filter_cand_xrules(&st, me, xrules, &legal, thestae.clone());
    assert_eq!(filtered, thestae, "hard filter fallback keeps the list");
    let resolved = xsoft_resolve((0, 1.0), None, marks[0], 3.0);
    assert_eq!(resolved.pick_j, 0);
    assert!(resolved.all_marked);
    assert!(!resolved.override_);
}

#[test]
fn lethal_shortcut_beats_xsoft() {
    let db = load_db();
    let mut st = started(&db, 7);
    let me = PlayerId::A;
    skip_to_player_turn(&db, &mut st, me, 4);
    clear_hand(&mut st, me);
    put_hand(&db, &mut st, me, THESTAE_STR);
    put_hand(&db, &mut st, me, CHEAP);
    put_field(&db, &mut st, me, CHEAP);
    give_pp(&mut st, me, 4, 4);
    st.player_mut(me).ep = 2;
    st.player_mut(me.opponent()).leader_defense = 1;
    let legal = legal_actions(&db, &st);
    assert!(legal.iter().any(|a| matches!(
        a,
        Action::Attack {
            target: arena_engine::AttackTarget::Leader,
            ..
        }
    )));
    let spec = format!("h0:value=v0,nodes=8,k=1,tkill=10000,xrules={XR},xsoft=3");
    let mut h = parse_h0(&spec);
    h.arm_explain();
    let mut rng = policy_rng(1);
    let idx = h.choose(&db, &st, &legal, &mut rng);
    let rec = h.take_explain().expect("explain");
    assert_eq!(rec.path, ChoosePath::TakeKill);
    assert!(matches!(
        legal[idx],
        Action::Attack {
            target: arena_engine::AttackTarget::Leader,
            ..
        }
    ));
}

#[test]
fn job_equals_native_xsoft_two_margins() {
    let (db, st, me) = setup_thestae();
    let legal = legal_actions(&db, &st);
    assert!(thestae1_applies(&st, me, &legal) || keep1_applies(&st, me));
    let mut n = 0u32;
    for margin in [3.0f32, 8.0] {
        let spec = format!("h0:value=v0,nodes=8,k=1,alloc=world,xrules={XR},xsoft={margin}");
        for threads in [1u32, 4] {
            let s = format!("{spec},threads={threads}");
            let native = choose_idx(&s, &db, &st, 1);
            let job = drive_job(&db, &st, &s, 1);
            assert_eq!(
                job, native,
                "job vs native margin={margin} threads={threads}"
            );
            n += 1;
        }
    }

    let forest = load_deck_file(FOREST);
    let abyss = load_deck_file("oracle/decks/meta-abyss-aggro.json");
    let mut state = new_game(
        &db,
        GameConfig {
            seed: 3,
            deck_a: forest.clone(),
            deck_b: abyss,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    let spec3 = format!("h0:value=v0,nodes=8,k=1,alloc=world,threads=1,xrules={XR},xsoft=3");
    let spec8 = format!("h0:value=v0,nodes=8,k=1,alloc=world,threads=1,xrules={XR},xsoft=8");
    let mut steps = 0u32;
    while state.winner.is_none() && steps < 400 && n < 30 {
        let legal = legal_actions(&db, &state);
        if legal.is_empty() {
            break;
        }
        if legal.len() > 1 && !matches!(state.phase, arena_engine::Phase::Mulligan { .. }) {
            let seed = 3 + u64::from(steps);
            for spec in [&spec3, &spec8] {
                let native = choose_idx(spec, &db, &state, seed);
                let job = drive_job(&db, &state, spec, seed);
                assert_eq!(
                    job, native,
                    "job vs native ply={steps} spec={spec} seed={seed}"
                );
                n += 1;
            }
        }
        let spec = if acting_player(&state) == PlayerId::A {
            spec3.as_str()
        } else {
            spec8.as_str()
        };
        let idx = choose_idx(spec, &db, &state, 3 + u64::from(steps));
        apply(&db, &mut state, legal[idx].clone()).ok();
        steps += 1;
    }
    assert!(n >= 30, "only {n} job=native comparisons");
}

#[test]
fn seeded_forest_combo_xsoft_games() {
    let db = load_db();
    let forest = load_deck_file(FOREST);
    assert!(deck_ready(&db, &forest));
    let opps = [
        "oracle/decks/meta-abyss-aggro.json",
        "oracle/decks/meta-dragon-aggro.json",
        "oracle/decks/meta-portal-cutthroat.json",
        "oracle/decks/meta-portal-af.json",
        "oracle/decks/meta-haven-amulet.json",
    ];
    for margin in [3.0f32, 8.0] {
        let spec = format!("{CHEAP_SPEC},xrules={XR},xsoft={margin}");
        let mut illegal = 0u32;
        let mut stuck = 0u32;
        let mut fires = arena_engine::policy::SearchStats::default();
        for opp_path in opps {
            let opp = load_deck_file(opp_path);
            assert!(deck_ready(&db, &opp), "{opp_path}");
            for (first, seed) in [(First::A, 1u64), (First::B, 2)] {
                let mut state = new_game(
                    &db,
                    GameConfig {
                        seed,
                        deck_a: forest.clone(),
                        deck_b: opp.clone(),
                        first,
                        opening_hands: None,
                    },
                )
                .expect("new_game");
                let mut a = parse_h0(&spec);
                let mut b = parse_h0(&spec);
                let mut rng = policy_rng(seed);
                let out = play_game(&db, &mut state, &mut a, &mut b, &mut rng);
                if out.end == End::Illegal {
                    illegal += 1;
                }
                if out.end == End::NoLegal {
                    stuck += 1;
                }
                fires.add(&a.stats);
                fires.add(&b.stats);
            }
        }
        let q = |p: f32| quantile(&fires.xsoft_gaps, p);
        eprintln!(
            "xsoft={margin}: marked_best thestae1={} pp4={} keep1={} combo3={} \
             override thestae1={} pp4={} keep1={} combo3={} \
             gaps n={} p50={:?} p90={:?} p100={:?} hard_drops thestae1={} pp4={} keep1={} combo3={} \
             illegal={illegal} stuck={stuck}",
            fires.xsoft_marked_best_thestae1,
            fires.xsoft_marked_best_pp4,
            fires.xsoft_marked_best_keep1,
            fires.xsoft_marked_best_combo3,
            fires.xsoft_override_thestae1,
            fires.xsoft_override_pp4,
            fires.xsoft_override_keep1,
            fires.xsoft_override_combo3,
            fires.xsoft_gap_n,
            q(0.5),
            q(0.9),
            q(1.0),
            fires.xrules_thestae1,
            fires.xrules_pp4,
            fires.xrules_keep1,
            fires.xrules_combo3,
        );
        assert_eq!(illegal, 0, "illegal applies margin={margin}");
        assert_eq!(stuck, 0, "stuck turns margin={margin}");
        assert_eq!(fires.xrules_pp4, 0, "hard pp4 drops with xsoft on");
        assert_eq!(fires.xrules_keep1, 0, "hard keep1 drops with xsoft on");
        assert_eq!(fires.xrules_combo3, 0, "hard combo3 drops with xsoft on");
        assert!(
            fires.xsoft_marked_best_pp4
                + fires.xsoft_marked_best_keep1
                + fires.xsoft_marked_best_combo3
                + fires.xsoft_marked_best_thestae1
                > 0,
            "no marked-best events margin={margin}"
        );
    }
}

#[test]
fn hard_xrules_still_drops_without_xsoft() {
    let db = load_db();
    let forest = load_deck_file(FOREST);
    let opp = load_deck_file("oracle/decks/meta-abyss-aggro.json");
    let mut state = new_game(
        &db,
        GameConfig {
            seed: 1,
            deck_a: forest,
            deck_b: opp,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    let mut a = parse_h0(CHEAP_HARD);
    let mut b = parse_h0(CHEAP_HARD);
    let mut rng = policy_rng(1);
    let _ = play_game(&db, &mut state, &mut a, &mut b, &mut rng);
    let mut fires = arena_engine::policy::SearchStats::default();
    fires.add(&a.stats);
    fires.add(&b.stats);
    assert_eq!(fires.xsoft_gap_n, 0);
    assert!(
        fires.xrules_pp4 + fires.xrules_keep1 + fires.xrules_combo3 + fires.xrules_thestae1 > 0
    );
}

fn set_body(st: &mut arena_engine::State, who: PlayerId, slot: u8, atk: i32, def: i32) {
    let f = st.field_inst_mut(who, slot).unwrap();
    f.attack = atk;
    f.defense = def;
    f.max_defense = def;
    f.flags.summoning_sick = false;
    f.flags.attacks_left = 1;
}

fn lost_thestae_board(db: &CardDb) -> (arena_engine::State, PlayerId) {
    let mut st = started(db, 9001);
    let me = PlayerId::A;
    skip_to_player_turn(db, &mut st, me, 4);
    clear_hand(&mut st, me);
    clear_hand(&mut st, me.opponent());
    put_hand(db, &mut st, me, THESTAE_STR);
    for _ in 0..5 {
        let slot = put_field(db, &mut st, me.opponent(), CHEAP);
        set_body(&mut st, me.opponent(), slot, 20, 20);
    }
    st.player_mut(me).leader_defense = 5;
    let mine = put_field(db, &mut st, me, CHEAP);
    set_body(&mut st, me, mine, 1, 1);
    give_pp(&mut st, me, 10, 10);
    st.player_mut(me).ep = 2;
    (st, me)
}

fn holdback_thestae_board(db: &CardDb) -> (arena_engine::State, PlayerId) {
    let mut st = started(db, 42);
    let me = PlayerId::A;
    skip_to_player_turn(db, &mut st, me, 4);
    clear_hand(&mut st, me);
    clear_hand(&mut st, me.opponent());
    put_hand(db, &mut st, me, THESTAE_STR);
    let mine = put_field(db, &mut st, me, CHEAP);
    set_body(&mut st, me, mine, 3, 3);
    if let Some(f) = st.field_inst_mut(me, mine) {
        f.evolved = true;
        f.traits.cant_attack_leader = Some(true);
    }
    let opp = put_field(db, &mut st, me.opponent(), CHEAP);
    set_body(&mut st, me.opponent(), opp, 1, 1);
    give_pp(&mut st, me, 6, 10);
    st.player_mut(me.opponent()).leader_defense = 20;
    st.player_mut(me).ep = 2;
    (st, me)
}

#[test]
fn xsoft_lost_rerank_skips_marked_thestae() {
    let db = load_db();
    let (st, me) = lost_thestae_board(&db);
    let legal = legal_actions(&db, &st);
    assert!(thestae1_applies(&st, me, &legal));
    assert!(legal.iter().any(|a| action_plays_thestae(&st, me, a)));
    let spec = "h0:value=v0,olethal=1,horizon=3,depth=3,k=1,nodes=512,hbcheck=0,hbk=0,info=all,wv=400,lostrank=200,xrules=thestae1,xsoft=10000";
    let mut h = parse_h0(spec);
    h.arm_explain();
    let mut rng = policy_rng(77);
    let pick = h.choose(&db, &st, &legal, &mut rng);
    let rec = h.take_explain().expect("explain");
    assert!(
        rec.lost_rerank.is_some(),
        "lost rerank should fire on this board"
    );
    assert!(
        !action_plays_thestae(&st, me, &legal[pick]),
        "lost rerank must not play marked Thestae"
    );
    assert!(
        h.stats.xsoft_post_blocked >= 1,
        "lostrank would have chosen Thestae and must be counted"
    );
}

#[test]
fn xsoft_holdback_skips_marked_play() {
    let db = load_db();
    let (st, me) = holdback_thestae_board(&db);
    let legal = legal_actions(&db, &st);
    assert!(thestae1_applies(&st, me, &legal));
    assert!(legal.iter().any(|a| matches!(a, Action::EndTurn)));
    assert!(legal.iter().any(|a| action_plays_thestae(&st, me, a)));
    let spec = "h0:value=v0,nodes=64,k=1,threads=1,hbcheck=2000,hbk=16,xrules=thestae1,xsoft=10000";
    let mut h = parse_h0(spec);
    h.arm_explain();
    let mut rng = policy_rng(1);
    let pick = h.choose(&db, &st, &legal, &mut rng);
    let rec = h.take_explain().expect("explain");
    assert!(
        !action_plays_thestae(&st, me, &legal[pick]),
        "holdback must not play marked Thestae; path={:?} pick={pick}",
        rec.path
    );
    let hard = "h0:value=v0,nodes=64,k=1,threads=1,hbcheck=2000,hbk=16,xrules=thestae1";
    let hard_pick = choose_idx(hard, &db, &st, 1);
    assert!(
        !action_plays_thestae(&st, me, &legal[hard_pick]),
        "hard filter baseline"
    );
}

#[test]
fn xsoft_override_survives_post_pick() {
    let (db, st, me) = setup_thestae();
    let legal = legal_actions(&db, &st);
    assert!(thestae1_applies(&st, me, &legal));
    let spec = "h0:value=v0,nodes=32,k=1,threads=1,hbcheck=2000,hbk=16,lostrank=200,xrules=thestae1,xsoft=0";
    let mut h = parse_h0(spec);
    h.arm_explain();
    let mut rng = policy_rng(1);
    let pick = h.choose(&db, &st, &legal, &mut rng);
    let rec = h.take_explain().expect("explain");
    if rec.xsoft.as_ref().is_some_and(|x| x.r#override) {
        assert!(
            action_plays_thestae(&st, me, &legal[pick]),
            "override must still play marked Thestae"
        );
        assert!(h.stats.xsoft_override_thestae1 >= 1);
    }
}

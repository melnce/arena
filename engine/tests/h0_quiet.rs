//! Quieter races (brief X49): synced draws, psync dice, lostrace, trim.

use std::collections::{BTreeMap, HashSet};

use arena_engine::{
    apply, apply_neutral, decode_engine_action, from_neutral, legal_actions, new_game,
    plans_look_world, policy_rng, rounds_look_world, world, Action, AnyPolicy, AttackTarget,
    CardId, CardInstance, CardKind, First, GameConfig, GameRng, H0Job, JobStep, NeutralAction,
    OpeningHands, Phase, Pick, PlayerId, Policy, Slot, State, BUILTIN_QUICK_V8_SPEC,
    BUILTIN_QUICK_V9_SPEC, H0,
};

mod common;
use common::*;

const VANILLA: &str = "88001110";
const TWO_COST: &str = "88001120";
const GOBLIN: &str = "11101110";

const DEFAULT_STRONG: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=256,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn chi2(obs: &[u64], n: u64, k: usize) -> f64 {
    let e = n as f64 / k as f64;
    obs.iter()
        .map(|&o| {
            let d = o as f64 - e;
            d * d / e
        })
        .sum()
}

fn expand_deck(counts: &BTreeMap<String, u32>) -> Vec<CardId> {
    let mut ids = Vec::new();
    for (k, n) in counts {
        let id = CardId::parse(k).unwrap_or_else(|| panic!("id {k}"));
        for _ in 0..*n {
            ids.push(id);
        }
    }
    ids
}

fn replay_lost_but_won(db: &arena_engine::CardDb) -> State {
    let raw = std::fs::read_to_string(fixtures_dir().join("lost-but-won.json"))
        .expect("lost-but-won.json");
    let v: serde_json::Value = serde_json::from_str(&raw).expect("json");
    let first = if v["first"].as_str() == Some("b") {
        First::B
    } else {
        First::A
    };
    let deck_a: BTreeMap<String, u32> =
        serde_json::from_value(v["deck_a"].clone()).expect("deck_a");
    let deck_b: BTreeMap<String, u32> =
        serde_json::from_value(v["deck_b"].clone()).expect("deck_b");
    let hands_a: Vec<String> =
        serde_json::from_value(v["opening_hands"]["a"].clone()).expect("hand a");
    let hands_b: Vec<String> =
        serde_json::from_value(v["opening_hands"]["b"].clone()).expect("hand b");
    let mut st = new_game(
        db,
        GameConfig {
            seed: 0,
            deck_a: expand_deck(&deck_a),
            deck_b: expand_deck(&deck_b),
            first,
            opening_hands: Some(OpeningHands {
                a: hands_a.iter().map(|s| cid(s)).collect(),
                b: hands_b.iter().map(|s| cid(s)).collect(),
            }),
        },
    )
    .expect("new_game");
    let steps = v["steps"].as_array().expect("steps");
    for (i, step) in steps.iter().enumerate() {
        let arr = step.as_array().expect("step pair");
        let neu: NeutralAction = serde_json::from_value(arr[0].clone())
            .unwrap_or_else(|e| panic!("step {i} action: {e}"));
        let picks: Vec<Pick> = serde_json::from_value(arr[1].clone())
            .unwrap_or_else(|e| panic!("step {i} picks: {e}"));
        st.rng = GameRng::scripted(picks, 0);
        apply_neutral(db, &mut st, &neu)
            .unwrap_or_else(|e| panic!("step {i} apply {neu:?}: {e:?}"));
    }
    st
}

fn draw_five_each(db: &arena_engine::CardDb, st: &mut State) -> (Vec<u32>, Vec<u32>) {
    let mut drawn_a = Vec::new();
    let mut drawn_b = Vec::new();
    for _ in 0..10 {
        let nxt = st.active.opponent();
        let before: HashSet<u32> = st.player(nxt).hand.iter().map(|c| c.id).collect();
        apply(db, st, Action::EndTurn).expect("EndTurn");
        let got: Vec<u32> = st
            .player(nxt)
            .hand
            .iter()
            .map(|c| c.id)
            .filter(|id| !before.contains(id))
            .collect();
        match nxt {
            PlayerId::A => drawn_a.extend(got),
            PlayerId::B => drawn_b.extend(got),
        }
        if drawn_a.len() >= 5 && drawn_b.len() >= 5 {
            break;
        }
    }
    drawn_a.truncate(5);
    drawn_b.truncate(5);
    (drawn_a, drawn_b)
}

fn mixed_deck(db: &arena_engine::CardDb, st: &mut State, who: PlayerId, n: usize) {
    st.player_mut(who).deck.clear();
    for i in 0..n {
        let id = format!("88001{:03}", 110 + i * 10);
        let card = db.card(cid(&id)).unwrap_or_else(|_| panic!("{id}"));
        let inst = CardInstance::from_card(card, st.alloc_id());
        st.player_mut(who).deck.push(inst);
    }
}

fn cand_kinds(cands: &[arena_engine::PlanCandExplain]) -> Vec<Vec<&'static str>> {
    cands
        .iter()
        .map(|c| {
            c.actions
                .iter()
                .map(|a| match a {
                    NeutralAction::BonusPp { .. } => "BonusPp",
                    NeutralAction::Play { .. } => "Play",
                    NeutralAction::EndTurn { .. } => "EndTurn",
                    NeutralAction::Attack { .. } => "Attack",
                    NeutralAction::Evolve { .. } => "Evolve",
                    NeutralAction::Choose { .. } => "Choose",
                    NeutralAction::Engage { .. } => "Engage",
                    NeutralAction::Fuse { .. } => "Fuse",
                    NeutralAction::Confirm { .. } => "Confirm",
                    NeutralAction::Mulligan { .. } => "Mulligan",
                })
                .collect()
        })
        .collect()
}

fn explain_plans(
    spec: &str,
    db: &arena_engine::CardDb,
    st: &State,
    seed: u64,
) -> (usize, Option<f32>, arena_engine::PlansExplain) {
    let legal = legal_actions(db, st);
    let mut h = parse_h0(spec);
    h.arm_explain();
    let idx = h.choose(db, st, &legal, &mut policy_rng(seed));
    let v = h.last_value();
    let rec = h.take_explain().expect("explain");
    (idx, v, rec.plans.expect("plans"))
}

fn drive_job(
    spec: &str,
    db: &arena_engine::CardDb,
    st: &State,
    seed: u64,
) -> (usize, Option<f32>, Option<arena_engine::ExplainRecord>) {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    job.arm_explain();
    loop {
        match step {
            JobStep::Done { index, value } => {
                let rec = job.take_explain();
                return (index as usize, value, rec);
            }
            JobStep::Kill { roll } => {
                if roll {
                    let out = arena_engine::kill_roll(db, st, spec, seed).expect("kill_roll");
                    step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
                } else {
                    let out = arena_engine::kill_det(db, st, spec, seed).expect("kill_det");
                    step = job.provide_kill_det(db, out).expect("provide_kill_det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Worlds { budgets } => {
                let mut outs = Vec::with_capacity(budgets.len());
                for (r, budget) in budgets.iter().enumerate() {
                    outs.push(world(db, st, spec, seed, r, *budget).expect("world"));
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
                let mut values = vec![0.0f32; tasks.len()];
                for (i, t) in tasks.iter().enumerate() {
                    let plan = &decoded[t.plan as usize];
                    values[i] = if t.stage >= 2 && t.stage % 2 == 0 {
                        rounds_look_world(spec, db, st, plan, plan_seed, t.world)
                            .expect("rounds look")
                    } else {
                        plans_look_world(spec, db, st, plan, plan_seed, t.world)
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

fn second_player_one_pp(db: &arena_engine::CardDb, card: &str) -> State {
    let mut st = started(db, 11);
    skip_to_player_turn(db, &mut st, PlayerId::B, 1);
    assert!(st.player(PlayerId::B).is_second);
    clear_hand(&mut st, PlayerId::B);
    put_hand(db, &mut st, PlayerId::B, card);
    give_pp(&mut st, PlayerId::B, 1, 1);
    st.player_mut(PlayerId::B).ep = 2;
    assert_eq!(st.active, PlayerId::B);
    assert!(legal_actions(db, &st)
        .iter()
        .any(|a| matches!(a, Action::BonusPp)));
    st
}

#[test]
fn synced_draws_fairly() {
    let n = 20_000u64;
    let k = 30usize;
    let ids: Vec<u32> = (1..=k as u32).collect();
    let mut first = vec![0u64; k];
    for seed in 0..n {
        let mut rng = GameRng::synced(seed);
        let i = rng.synced_draw(&ids).expect("draw");
        first[i] += 1;
        let mut left = ids.clone();
        let mut seen = HashSet::new();
        seen.insert(left.remove(i));
        for _ in 0..9 {
            let j = rng.synced_draw(&left).expect("draw");
            let id = left.remove(j);
            assert!(seen.insert(id), "repeated instance {id}");
        }
        assert_eq!(seen.len(), 10);
        assert_eq!(left.len(), k - 10);
        let mut all = seen.into_iter().chain(left).collect::<Vec<_>>();
        all.sort();
        assert_eq!(all, ids);
    }
    let x2 = chi2(&first, n, k);
    assert!(
        x2 < 60.0,
        "chi-square {x2} on first card of 30, counts={first:?}"
    );

    let trio = [10u32, 11, 12, 1, 2, 3];
    let mut type_a = 0u64;
    let mut singles = [0u64; 3];
    let n2 = 20_000u64;
    for seed in 0..n2 {
        let mut rng = GameRng::synced(seed.wrapping_add(0x10000));
        let i = rng.synced_draw(&trio).unwrap();
        match trio[i] {
            10..=12 => type_a += 1,
            1 => singles[0] += 1,
            2 => singles[1] += 1,
            3 => singles[2] += 1,
            _ => {}
        }
    }
    let single_sum: u64 = singles.iter().sum();
    let d = (type_a as f64 - single_sum as f64).abs();
    assert!(
        d < 400.0,
        "three copies {type_a} vs three singles {single_sum} ({singles:?})"
    );
}

#[test]
fn synced_fingerprint_moves_on_draw_and_roll() {
    let mut rng = GameRng::synced(7);
    let f0 = rng.fingerprint();
    rng.synced_draw(&[3, 8, 15]);
    let f1 = rng.fingerprint();
    assert_ne!(f0, f1, "draw must change the fingerprint");
    rng.gen_range(6);
    let f2 = rng.fingerprint();
    assert_ne!(f1, f2, "roll must change the fingerprint");
    rng.next_turn(2, true);
    let f3 = rng.fingerprint();
    assert_ne!(f2, f3, "next_turn must change the fingerprint");
}

#[test]
fn rsync_same_next_five_cards() {
    let db = load_db();
    let mut base = started(&db, 99);
    mixed_deck(&db, &mut base, PlayerId::A, 20);
    mixed_deck(&db, &mut base, PlayerId::B, 20);
    clear_hand(&mut base, PlayerId::A);
    clear_hand(&mut base, PlayerId::B);
    let extra = db.card(cid(TWO_COST)).expect("2-cost");
    let mut with = base.clone();
    let mut without_a = base.clone();
    let mut without_b = base.clone();
    let swap = CardInstance::from_card(extra, with.alloc_id());
    with.player_mut(PlayerId::A).hand.push(swap.clone());
    without_b.player_mut(PlayerId::A).hand.push(swap);
    for _ in 0..5 {
        without_b.rng.gen_range(6);
    }
    with.rng = GameRng::synced(0x51C);
    let mut with2 = base.clone();
    let id2 = with2.alloc_id();
    with2
        .player_mut(PlayerId::A)
        .hand
        .push(CardInstance::from_card(extra, id2));
    for _ in 0..5 {
        with2.rng.gen_range(6);
    }
    with2.rng = GameRng::synced(0x51C);
    let (a1, b1) = draw_five_each(&db, &mut with);
    let (a2, b2) = draw_five_each(&db, &mut with2);
    assert_eq!(a1, a2, "rsync A draws");
    assert_eq!(b1, b2, "rsync B draws");
    assert_eq!(a1.len(), 5);
    assert_eq!(b1.len(), 5);

    let (ua, ub) = draw_five_each(&db, &mut without_a);
    let (va, vb) = draw_five_each(&db, &mut without_b);
    assert_ne!(
        (ua, ub),
        (va, vb),
        "without rsync the extra hits must desync later draws"
    );
}

#[test]
fn synced_draws_card_put_into_deck_and_filtered() {
    let db = load_db();
    let mut st = started(&db, 3);
    let card = db.card(cid(TWO_COST)).expect("2-cost");
    let inst = CardInstance::from_card(card, st.alloc_id());
    let id = inst.id;
    st.player_mut(PlayerId::B).deck.clear();
    st.player_mut(PlayerId::B).deck.push(inst.clone());
    st.rng = GameRng::synced(9);
    let before: HashSet<u32> = st.player(PlayerId::B).hand.iter().map(|c| c.id).collect();
    apply(&db, &mut st, Action::EndTurn).expect("EndTurn");
    assert!(
        st.player(PlayerId::B)
            .hand
            .iter()
            .any(|c| c.id == id && !before.contains(&c.id)),
        "card put into the deck must be drawable"
    );

    let mut st = started(&db, 4);
    put_field(&db, &mut st, PlayerId::A, VANILLA);
    put_field(&db, &mut st, PlayerId::B, GOBLIN);
    let cheap = db.card(cid(VANILLA)).expect("1-cost");
    let two = db.card(cid(TWO_COST)).expect("2-cost");
    assert_eq!(cheap.cost(), 1);
    assert_eq!(two.cost(), 2);
    assert_eq!(cheap.kind(), CardKind::Follower);
    let mut deck = Vec::new();
    deck.push(CardInstance::from_card(cheap, st.alloc_id()));
    let match_a = CardInstance::from_card(two, st.alloc_id());
    let match_b = CardInstance::from_card(two, st.alloc_id());
    let miss = CardInstance::from_card(cheap, st.alloc_id());
    deck.push(match_a.clone());
    deck.push(miss.clone());
    deck.push(match_b.clone());
    let matching = [match_a.id, match_b.id];
    let mut order = GameRng::synced(21);
    let want = matching[order.synced_draw(&matching).unwrap()];
    st.player_mut(PlayerId::B).deck.clear();
    for c in deck {
        st.player_mut(PlayerId::B).deck.push(c);
    }
    st.rng = GameRng::synced(21);
    let before: HashSet<u32> = st.player(PlayerId::B).hand.iter().map(|c| c.id).collect();
    apply(
        &db,
        &mut st,
        Action::Attack {
            attacker: Slot(0),
            target: AttackTarget::Slot(Slot(0)),
        },
    )
    .expect("attack goblin");
    let drawn: Vec<u32> = st
        .player(PlayerId::B)
        .hand
        .iter()
        .map(|c| c.id)
        .filter(|id| !before.contains(id))
        .collect();
    assert_eq!(
        drawn,
        vec![want],
        "filtered draw must take the first matching card of the order"
    );
    assert!(
        !drawn.contains(&miss.id),
        "filtered draw must not take a non-matching card"
    );
}

#[test]
fn quick_bot_does_not_look_at_synced_order() {
    let db = load_db();
    let stems = [
        "s11-rune-spell",
        "s11-dragon-fennie",
        "s11-portal-puppet",
        "s11-sword-enhance",
        "s11-haven-elana",
        "s11-abyss-vania",
    ];
    let decks: Vec<Vec<CardId>> = stems
        .iter()
        .map(|s| load_deck_file(repo_root().join(format!("oracle/decks/{s}.json"))))
        .collect();
    let mut play = parse_h0("h0:nodes=40,threads=1,alloc=world");
    let mut pos = Vec::new();
    for (pi, pair) in [(0, 1), (2, 3), (4, 5), (0, 3), (2, 5)].iter().enumerate() {
        if pos.len() >= 10 {
            break;
        }
        let seed = 20_261_228 + pi as u64 * 13;
        let Ok(mut st) = new_game(
            &db,
            GameConfig {
                seed,
                deck_a: decks[pair.0].clone(),
                deck_b: decks[pair.1].clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        let mut rng = policy_rng(seed);
        let mut steps = 0u32;
        while st.winner.is_none() && steps < 80 && pos.len() < 10 {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            if !matches!(st.phase, Phase::Mulligan { .. }) && legal.len() >= 2 && steps >= 8 {
                pos.push(st.clone());
            }
            let idx = play.choose(&db, &st, &legal, &mut rng);
            if apply(&db, &mut st, legal[idx].clone()).is_err() {
                break;
            }
            steps += 1;
        }
    }
    assert!(pos.len() >= 10, "need 10 race positions, got {}", pos.len());
    for (i, st) in pos.iter().take(10).enumerate() {
        let legal = legal_actions(&db, st);
        for spec in [BUILTIN_QUICK_V8_SPEC, BUILTIN_QUICK_V9_SPEC] {
            let mut a = st.clone();
            let mut b = st.clone();
            a.rng = GameRng::synced(1);
            b.rng = GameRng::synced(2);
            let mut bot_a = parse_h0(spec);
            let mut bot_b = parse_h0(spec);
            let ia = bot_a.choose(&db, &a, &legal, &mut policy_rng(i as u64 + 1));
            let ib = bot_b.choose(&db, &b, &legal, &mut policy_rng(i as u64 + 1));
            assert_eq!(
                ia, ib,
                "pos {i} spec {spec}: synced seed of the position must not change the action"
            );
        }
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "release: lostrace Full strength")]
fn lostrace_finds_the_kill() {
    let db = load_db();
    let st = replay_lost_but_won(&db);
    assert_eq!(st.active, PlayerId::A);
    assert_eq!(st.turn, 11);
    assert_eq!(st.player(PlayerId::A).pp, 10);
    assert_eq!(st.player(PlayerId::A).sep, 1);
    let spec = DEFAULT_STRONG.replace("threads=8", "threads=1");
    for seed in [0u64, 1, 2] {
        let legal = legal_actions(&db, &st);
        let mut h = parse_h0(&spec);
        h.arm_explain();
        let idx = h.choose(&db, &st, &legal, &mut policy_rng(seed));
        let v = h.last_value().expect("value");
        assert!((v - 80.0).abs() < 0.51, "seed {seed} value {v}, want 80");
        let rec = h.take_explain().expect("explain");
        let pe = rec.plans.expect("plans");
        assert!(
            !pe.candidates.is_empty(),
            "seed {seed} lostrace must keep candidates"
        );
        let chosen = &pe.candidates[pe.chosen.min(pe.candidates.len() - 1)];
        let mut x = st.clone();
        x.rng = GameRng::live(seed);
        if chosen.actions.is_empty() {
            apply(&db, &mut x, legal[idx].clone()).expect("first");
        } else {
            for neu in &chosen.actions {
                let a = from_neutral(&x, neu).unwrap_or_else(|| panic!("from_neutral {neu:?}"));
                apply(&db, &mut x, a).unwrap_or_else(|e| panic!("apply {neu:?}: {e:?}"));
                if x.winner.is_some() {
                    break;
                }
            }
        }
        assert_eq!(
            x.winner,
            Some(PlayerId::A),
            "seed {seed} line must win at once"
        );
    }
    let off = spec.replace("lostrace=1,", "").replace(",lostrace=1", "");
    assert!(!off.contains("lostrace="), "{off}");
    for seed in [0u64, 1, 2] {
        let legal = legal_actions(&db, &st);
        let mut h = parse_h0(&off);
        h.arm_explain();
        let _idx = h.choose(&db, &st, &legal, &mut policy_rng(seed));
        let v = h.last_value().expect("value");
        assert!(
            (v + 80.0).abs() < 0.51,
            "seed {seed} without lostrace value {v}, want -80"
        );
        let rec = h.take_explain().expect("explain");
        let n = rec.plans.as_ref().map(|p| p.candidates.len()).unwrap_or(0);
        assert!(
            n <= 1,
            "seed {seed} without lostrace must not look at other lines, n={n}"
        );
        if let Some(pe) = rec.plans.as_ref() {
            assert!(
                pe.candidates.iter().all(|c| c.round_count == 0),
                "seed {seed} without lostrace raced: {:?}",
                pe.candidates
            );
        }
    }
}

#[test]
fn trim_drops_idle_bonus_pp() {
    let db = load_db();
    let st = second_player_one_pp(&db, VANILLA);
    let base = "h0:value=v0,nodes=256,k=8,horizon=3,alloc=world,threads=1,plans=16,planw=4,planbonus=1,rounds=2,roundbot=h0-quick-v8";
    let on = format!("{base},trim=1");
    let (_idx, _v, pe) = explain_plans(&on, &db, &st, 1);
    let kinds = cand_kinds(&pe.candidates);
    assert!(!kinds.is_empty(), "trim must still leave lines: {kinds:?}");
    for k in &kinds {
        assert!(
            k.as_slice() != ["BonusPp", "EndTurn"],
            "idle BonusPp, EndTurn: {kinds:?}"
        );
        assert!(
            k.as_slice() != ["BonusPp", "Play", "EndTurn"],
            "idle BonusPp, Play, EndTurn: {kinds:?}"
        );
    }
    let (_idx, _v, pe_off) = explain_plans(base, &db, &st, 1);
    let off_kinds = cand_kinds(&pe_off.candidates);
    assert!(
        kinds.iter().all(|k| !k.contains(&"BonusPp")),
        "trim must drop idle Extra PP: {kinds:?}"
    );
    assert!(
        off_kinds.iter().any(|k| k.contains(&"BonusPp")),
        "without trim the idle Extra PP lines stay: {off_kinds:?}"
    );

    let need = second_player_one_pp(&db, TWO_COST);
    let (_idx, _v, pe_need) = explain_plans(&on, &db, &need, 1);
    let need_kinds = cand_kinds(&pe_need.candidates);
    assert!(
        need_kinds.iter().any(|k| k.contains(&"BonusPp")),
        "a line that needs the point must keep BonusPp: {need_kinds:?}"
    );

    let legal = legal_actions(&db, &st);
    let mut h = parse_h0(&on);
    h.arm_explain();
    let idx = h.choose(&db, &st, &legal, &mut policy_rng(1));
    let v = h.last_value();
    let rec = h.take_explain().expect("native explain");
    let pe = rec.plans.expect("native plans");
    let (jidx, jv, jrec) = drive_job(&on, &db, &st, 1);
    assert_eq!(jidx, idx, "trim native vs job action");
    assert_eq!(
        jv.map(f32::to_bits),
        v.map(f32::to_bits),
        "trim native vs job value"
    );
    let jpe = jrec.expect("job explain").plans.expect("job plans");
    assert_eq!(
        pe.candidates.len(),
        jpe.candidates.len(),
        "trim native vs job n cands"
    );
}

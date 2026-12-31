//! `planopen`: lines that stop at a draw or a random result. The rest is decided with the cards that
//! are then in hand, in the games of the race as well as at the table.

use arena_engine::{
    acting_player, apply, legal_actions, policy_rng, Action, AnyPolicy, CardDb, Policy, State,
};

mod common;
use common::decide::*;
use common::*;

/// A small Full, one thread.
const BASE: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=16,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planvarof=1,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=4,okcheck=32,endw=64,endp=4,endcost=0.0003,endpk=4,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1";

/// Turn 11 of a match on the site. The strongest play draws with Divine Evidence and decides then.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: small Full strength")]
fn the_rest_is_decided_after_the_draw() {
    let db = load_db();
    let (st, _) = replay_match(&db, "open-evidence.json");
    let spec = format!("{BASE},planopen=1");
    let mut open = 0;
    for seed in 1u64..5 {
        let mut h = parse_h0(&spec);
        h.arm_explain();
        let legal = legal_actions(&db, &st);
        let idx = h.choose(&db, &st, &legal, &mut policy_rng(seed));
        let v = h.last_value();
        let pe = h.take_explain().expect("explain").plans.expect("plans");
        let line = &pe.candidates[pe.chosen];

        // The browser plays the same and carries the whole line into the next decision.
        let (jdx, w, rest) = job_line(&db, &st, &spec, seed);
        assert_eq!((idx, v), (jdx, w), "seed {seed}: {line:?}");
        assert!(rest.contains(&Action::EndTurn), "seed {seed}: {rest:?}");
        if line.src.as_deref() == Some("open") {
            open += 1;
            assert!(rest.len() >= line.actions.len(), "seed {seed}: {rest:?}");
            follows_and_thinks_again(&db, &st, &spec, seed, line.actions.len());
        }
    }
    assert!(open >= 2, "{open} open lines were played");
}

/// Plays `n` moves of a line that was cut at a draw: the bot follows it without thinking, and the
/// move after it comes from a new search.
fn follows_and_thinks_again(db: &CardDb, st: &State, spec: &str, seed: u64, n: usize) {
    let mut h = parse_h0(spec);
    let (mut pos, me, mut rng) = (st.clone(), acting_player(st), policy_rng(seed));
    for i in 0..=n {
        let legal = legal_actions(db, &pos);
        assert_eq!(acting_player(&pos), me, "seed {seed}: move {i}");
        let before = h.stats.plans_followed;
        let idx = h.choose(db, &pos, &legal, &mut rng);
        let followed = h.stats.plans_followed > before;
        assert_eq!(followed, 0 < i && i < n, "seed {seed}: move {i} of {n}");
        apply(db, &mut pos, legal[idx].clone()).expect("legal");
    }
}

#[test]
fn the_key_parses() {
    let on = AnyPolicy::parse_spec(&format!("{BASE},planopen=1")).expect("spec");
    assert!(on.spec().contains("planopen=1"), "{}", on.spec());
    assert_eq!(
        AnyPolicy::parse_spec(&on.spec()).expect("again").spec(),
        on.spec()
    );
    let off = AnyPolicy::parse_spec(&format!("{BASE},planopen=0")).expect("spec");
    assert_eq!(
        off.spec(),
        AnyPolicy::parse_spec(BASE).expect("spec").spec()
    );
    assert!(!off.spec().contains("planopen"));
    assert!(AnyPolicy::parse_spec(&format!("{BASE},planopen=2")).is_err());
    assert!(AnyPolicy::parse_spec("h0:nodes=80,planopen=1").is_err());
}

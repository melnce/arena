//! Bot own-kill floor on opponent-reply leaves (`ownkill`).

use arena_engine::{
    acting_player, apply, legal_actions, policy_rng, AnyPolicy, CardDb, Phase, PlayerId, Policy,
    H0,
};

mod common;
use common::*;

const VANILLA: &str = "88001110";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn set_body(state: &mut arena_engine::State, who: PlayerId, slot: u8, atk: i32, def: i32) {
    let f = state.field_inst_mut(who, slot).unwrap();
    f.attack = atk;
    f.defense = def;
    f.max_defense = def;
    f.flags.summoning_sick = false;
    f.flags.attacks_left = 1;
}

/// Opponent ends turn; bot (A) has four 2/2 bodies and a face line for 8 damage
/// vs leader 6.
fn bot_face_lethal_after_opp_turn(db: &CardDb) -> arena_engine::State {
    let mut st = started(db, 77_001);
    clear_hand(&mut st, PlayerId::A);
    clear_hand(&mut st, PlayerId::B);
    st.player_mut(PlayerId::A).leader_defense = 20;
    st.player_mut(PlayerId::B).leader_defense = 6;
    give_pp(&mut st, PlayerId::B, 10, 10);
    for _ in 0..4 {
        let slot = put_field(db, &mut st, PlayerId::A, VANILLA);
        set_body(&mut st, PlayerId::A, slot, 2, 2);
    }
    if acting_player(&st) == PlayerId::A {
        apply(&db, &mut st, arena_engine::Action::EndTurn).expect("A EndTurn");
    }
    assert_eq!(acting_player(&st), PlayerId::B);
    assert!(matches!(st.phase, Phase::Main));
    st
}

const REPLY_BASE: &str = "h0:value=v0,olethal=0,odepth=0,wv=300,nodes=16000";

#[test]
fn ownkill_spec_round_trip() {
    assert_eq!(
        AnyPolicy::parse_spec("h0:ownkill=50").unwrap().spec(),
        "h0:ownkill=50"
    );
    let both = AnyPolicy::parse_spec("h0:ownkill=80,value=v0").unwrap();
    assert_eq!(AnyPolicy::parse_spec(&both.spec()).unwrap(), both);
    assert!(AnyPolicy::parse_spec("h0:ownkill=-1").is_err());
}

#[test]
fn ownkill_raises_reply_leaf_when_bot_has_face_kill() {
    let db = load_db();
    let st = bot_face_lethal_after_opp_turn(&db);
    let off_spec = format!("{REPLY_BASE},ownkill=0");
    let on_spec = format!("{REPLY_BASE},ownkill=80");
    let mut off = parse_h0(&off_spec);
    let mut on = parse_h0(&on_spec);
    let off_v = off.opponent_value(&db, &st, PlayerId::A);
    let on_v = on.opponent_value(&db, &st, PlayerId::A);
    assert_eq!(off.stats.ownkill_checks, 0, "ownkill=0 must not sweep");
    assert_eq!(
        on.stats.ownkill_checks, 1,
        "greedy reply must check the minimum line"
    );
    assert_eq!(on.stats.ownkill_found, 1);
    assert!(
        on_v >= 80.0,
        "with ownkill=80 expect floor 80, got {on_v} (off={off_v})"
    );
    // Before engine support this fails: on_v tracks off_v and ownkill_found stays 0.
    assert!(
        on_v > off_v + 1e-3 || (off_v < 80.0 && on_v >= 80.0),
        "ownkill must raise a low leaf: off={off_v} on={on_v}"
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore)]
fn ownkill_threads_agree_on_face_kill_fixture() {
    let db = load_db();
    let mut st = bot_face_lethal_after_opp_turn(&db);
    apply(&db, &mut st, arena_engine::Action::EndTurn).expect("opp EndTurn");
    assert_eq!(acting_player(&st), PlayerId::A);
    let spec = format!(
        "{REPLY_BASE},ownkill=80,k=4,alloc=world,threads=1,info=all,hbcheck=0"
    );
    let legal = legal_actions(&db, &st);
    let mut h1 = parse_h0(&spec);
    h1.threads = 1;
    let mut h4 = parse_h0(&spec);
    h4.threads = 4;
    let mut rng1 = policy_rng(901);
    let mut rng4 = policy_rng(901);
    let i1 = h1.choose(&db, &st, &legal, &mut rng1);
    let i4 = h4.choose(&db, &st, &legal, &mut rng4);
    assert_eq!(i1, i4, "threads=1 and threads=4 must match on ownkill pick");
}
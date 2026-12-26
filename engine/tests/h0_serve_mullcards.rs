//! Served `mullcards=h0-mullcards-v3`: only the opening mask changes.

use arena_engine::{
    apply, hash, legal_actions, new_game, policy_rng, Action, AnyPolicy, CardId, First, GameConfig,
    Phase, PlayerId, Policy,
};

mod common;
use common::*;

const DEFAULT_STRONG: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planadapt=2,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=2048,endp=12,endcost=0.0005,endpk=4";
const DEFAULT_MAX: &str = "h0:nodes=64000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planadapt=2,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=4096,endp=16,okcheck=32,endcost=0.0003,endpk=4";

fn patch_h0_spec(spec: &str, patches: &[(&str, &str)]) -> String {
    let spec = spec.trim();
    assert!(spec.starts_with("h0:"), "{spec}");
    let mut parts: Vec<String> = spec[3..]
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    for &(key, val) in patches {
        let mut found = false;
        for p in &mut parts {
            if p.split('=').next() == Some(key) {
                *p = format!("{key}={val}");
                found = true;
                break;
            }
        }
        if !found {
            parts.push(format!("{key}={val}"));
        }
    }
    format!("h0:{}", parts.join(","))
}

fn drop_key(spec: &str, key: &str) -> String {
    let spec = spec.trim();
    let parts: Vec<String> = spec[3..]
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty() && p.split('=').next() != Some(key))
        .collect();
    format!("h0:{}", parts.join(","))
}

fn drop_follow_keys(spec: &str) -> String {
    let spec = spec.trim();
    assert!(spec.starts_with("h0:"), "{spec}");
    let parts: Vec<String> = spec[3..]
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| {
            let key = p.split('=').next().unwrap_or("");
            !key.starts_with("plan")
                && !key.starts_with("round")
                && !key.starts_with("bestof")
                && key != "okcheck"
                && key != "oknodes"
                && key != "oknear"
                && key != "endw"
                && key != "endp"
                && key != "endcost"
                && key != "endsys"
                && key != "endsd"
                && key != "endnodes"
                && key != "endcap"
                && key != "endpk"
                && !p.is_empty()
        })
        .collect();
    format!("h0:{}", parts.join(","))
}

fn cheap(spec: &str) -> String {
    // Mulligan identity only needs the opening mask. Full/Max now carry
    // plans/rounds/hand; those would search instead of scoring the leaf mull.
    patch_h0_spec(
        &drop_key(&drop_follow_keys(spec), "hand"),
        &[
            ("nodes", "64"),
            ("k", "2"),
            ("threads", "1"),
            ("tkill", "0"),
            ("tkroll", "0"),
            ("hbcheck", "0"),
            ("hbk", "0"),
            ("lostrank", "0"),
        ],
    )
}

fn parse_policy(spec: &str) -> AnyPolicy {
    AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}"))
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

fn drive_to_first_main(
    db: &arena_engine::CardDb,
    spec: &str,
    seed: u64,
    deck_a: &[CardId],
    deck_b: &[CardId],
) -> (u64, usize) {
    let mut st = new_game(
        db,
        GameConfig {
            seed,
            deck_a: deck_a.to_vec(),
            deck_b: deck_b.to_vec(),
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    let mut a = parse_policy(spec);
    let mut b = parse_policy(spec);
    let mut rng = policy_rng(seed);
    while let Phase::Mulligan { player } = st.phase {
        let legal = legal_actions(db, &st);
        let pol = if player == PlayerId::A {
            &mut a
        } else {
            &mut b
        };
        let idx = pol.choose(db, &st, &legal, &mut rng);
        apply(db, &mut st, legal[idx].clone()).expect("mulligan");
    }
    let legal = legal_actions(db, &st);
    let actor = st.active;
    let pol = if actor == PlayerId::A { &mut a } else { &mut b };
    let idx = pol.choose(db, &st, &legal, &mut rng);
    (hash(&st), idx)
}

#[test]
#[cfg_attr(debug_assertions, ignore)]
fn served_mullcards_only_changes_mulligan() {
    let db = load_db();
    let stems = meta_stems();
    assert_eq!(stems.len(), 16);
    let decks: Vec<Vec<CardId>> = stems.iter().map(|s| load_meta(s)).collect();
    let mut games = 0u32;
    let mut same_hands = 0u32;
    for spec_on in [cheap(DEFAULT_STRONG), cheap(DEFAULT_MAX)] {
        let spec_off = drop_key(&spec_on, "mullcards");
        for g in 0u32..30 {
            let i = (g as usize) % 16;
            let j = (i + 3 + (g as usize / 16)) % 16;
            let seed = 1000 + u64::from(g);
            let (on_hash, on_idx) = drive_to_first_main(&db, &spec_on, seed, &decks[i], &decks[j]);
            let (off_hash, off_idx) =
                drive_to_first_main(&db, &spec_off, seed, &decks[i], &decks[j]);
            games += 1;
            if on_hash == off_hash {
                same_hands += 1;
                assert_eq!(
                    on_idx, off_idx,
                    "first post-mulligan action drifted g={g} seed={seed}"
                );
            }
        }
    }
    eprintln!("served_mullcards 60 games: same_hands={same_hands}/{games}");
    assert_eq!(games, 60);
    assert!(
        same_hands > 0,
        "every opening hand changed; cannot check post-mulligan identity"
    );
}

fn reach_mulligan(
    db: &arena_engine::CardDb,
    deck_a: &[CardId],
    deck_b: &[CardId],
    seed: u64,
    want: PlayerId,
) -> arena_engine::State {
    let mut st = new_game(
        db,
        GameConfig {
            seed,
            deck_a: deck_a.to_vec(),
            deck_b: deck_b.to_vec(),
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    let mut builtin = parse_policy("h0:mull=builtin");
    let mut rng = policy_rng(seed);
    loop {
        match st.phase {
            Phase::Mulligan { player } if player == want => return st,
            Phase::Mulligan { .. } => {
                let legal = legal_actions(db, &st);
                let idx = builtin.choose(db, &st, &legal, &mut rng);
                arena_engine::apply(db, &mut st, legal[idx].clone()).expect("builtin mull");
            }
            _ => panic!("expected mulligan, got {:?}", st.phase),
        }
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore)]
fn served_mullcards_mask_share_320() {
    let db = load_db();
    let stems = meta_stems();
    let decks: Vec<Vec<CardId>> = stems.iter().map(|s| load_meta(s)).collect();
    let on_spec = "h0:net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,threads=1";
    let off_spec = "h0:net=h0-value-v106,mull=leaf,mulls=256,threads=1";
    let mut total = 0u32;
    let mut changed = 0u32;
    for n in 0..320u32 {
        let i = (n as usize) % 16;
        let j = (i + 1 + (n as usize / 16)) % 16;
        let seed = 2000 + u64::from(n);
        let want = if n % 2 == 0 { PlayerId::A } else { PlayerId::B };
        let st = reach_mulligan(&db, &decks[i], &decks[j], seed, want);
        let legal = legal_actions(&db, &st);
        let bot_seed = seed ^ 0x9e37_79b9;
        let mut on = parse_policy(on_spec);
        let mut off = parse_policy(off_spec);
        let on_idx = on.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
        let off_idx = off.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
        let mask = |idx: usize| match &legal[idx] {
            Action::MulliganConfirm { swap } => *swap,
            _ => [false; 4],
        };
        total += 1;
        if mask(on_idx) != mask(off_idx) {
            changed += 1;
        }
    }
    let share = changed as f64 / total as f64;
    eprintln!(
        "served_mullcards 320 openings mulls=256 net=h0-value-v106 changed={changed}/{total} ({:.1}%)",
        100.0 * share
    );
    assert_eq!(total, 320);
    assert!(
        share >= 0.25,
        "changed {changed}/{total} = {share:.3} < 0.25"
    );
}

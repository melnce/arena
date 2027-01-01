//! The first turns of the bot: games to the end for every raced line (`endscreen`, `endabs`, `endearly`) and longer
//! games in the last stage (`earlycap`).

use arena_engine::AnyPolicy;

mod common;
use common::decide::*;
use common::*;

const NORMAGDALA: &str = "10944120";
const FENNIE: &str = "11144110";

/// A small Full: the keys that matter here, one thread.
const BASE: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0003,endpk=4,lostrace=1,trim=1,rsync=1";
const SCREEN: &str = ",endabs=4,endscreen=16,endearly=3";

/// A cheaper card pays off after the race's last half-turn. Without the screening the line loses
/// the race and never gets a game to the end.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: screening Full strength")]
fn screening_finds_the_card_that_pays_later() {
    let db = load_db();
    for (file, card) in [
        ("gifts-normagdala.json", NORMAGDALA),
        ("gifts-fennie.json", FENNIE),
    ] {
        let st = replay(&db, file);
        assert_eq!(st.turn, 3, "{file}");
        for seed in [0u64, 1, 2] {
            let (_, _, line, games) = native(&db, &st, &format!("{BASE}{SCREEN}"), seed);
            assert!(
                line.contains(&format!("{{\"card\":\"{card}\"}}")),
                "{file} seed {seed}: {line}"
            );
            assert!(games >= 16 * 3, "{file} seed {seed}: {games} games");
            let (_, _, line, _) = native(&db, &st, BASE, seed);
            assert!(
                !line.contains(&format!("{{\"card\":\"{card}\"}}")),
                "{file} seed {seed}: the old Full: {line}"
            );
        }
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "release: screening job matches native")]
fn screening_job_matches_native() {
    let db = load_db();
    for file in ["gifts-normagdala.json", "gifts-fennie.json"] {
        let st = replay(&db, file);
        for (keys, seed) in [
            (SCREEN, 0u64),
            (",endabs=4,endscreen=16", 1),
            (",endscreen=24,endscreenn=6", 2),
            (",endabs=6", 3),
        ] {
            let spec = format!("{BASE}{keys}");
            let (idx, v, line, _) = native(&db, &st, &spec, seed);
            let (jdx, w) = job(&db, &st, &spec, seed);
            assert_eq!(idx, jdx, "{file} {keys}: {line}");
            assert_eq!(Some(v), w, "{file} {keys}: {line}");
        }
    }
}

/// After the bot's turn `endearly` the keys change nothing.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: endearly switches the keys off")]
fn endearly_switches_the_keys_off() {
    let db = load_db();
    let st = replay(&db, "gifts-fennie.json");
    for seed in [0u64, 1] {
        let off = native(&db, &st, BASE, seed);
        let late = native(
            &db,
            &st,
            &format!("{BASE},endabs=4,endscreen=16,endearly=2"),
            seed,
        );
        assert_eq!(off, late, "seed {seed}");
        let on = native(&db, &st, &format!("{BASE},endabs=4,endscreen=16"), seed);
        let early = native(&db, &st, &format!("{BASE}{SCREEN}"), seed);
        assert_eq!(on, early, "seed {seed}");
        assert_ne!(off.2, on.2, "seed {seed}");
    }
}

/// The small Full with the short games of the served one.
fn short_games() -> String {
    format!(
        "{}{SCREEN},roundavg=4-4,endcap=5",
        BASE.replace("rounds=2", "rounds=3")
    )
}

/// Up to the bot's turn `endearly` the games of the last stage go on for `earlycap` half-turns, after it for `endcap`.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: longer games in the first turns")]
fn games_are_longer_only_in_the_first_turns() {
    let db = load_db();
    let st = replay(&db, "gifts-fennie.json");
    let short = short_games();
    for seed in [0u64, 1] {
        let early = native(&db, &st, &format!("{short},earlycap=7"), seed);
        let long = short.replace("endcap=5", "endcap=7");
        assert_eq!(early, native(&db, &st, &long, seed), "seed {seed}");
        let later = short.replace("endearly=3", "endearly=2");
        assert_eq!(
            native(&db, &st, &format!("{later},earlycap=7"), seed),
            native(&db, &st, &later, seed),
            "seed {seed}: the third turn is no early turn"
        );
    }
}

/// Dragonsign for the extra play point looks better for five half-turns. After seven the games show what the point
/// would have brought later.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release: longer games keep the extra play point"
)]
fn longer_games_keep_the_extra_play_point() {
    let db = load_db();
    let st = replay(&db, "early-extra-point.json");
    for seed in [0u64, 1, 2] {
        let (_, _, line, _) = native(&db, &st, &short_games(), seed);
        assert!(line.contains("bonus_pp"), "seed {seed}: {line}");
        let (_, _, line, _) = native(&db, &st, &format!("{},earlycap=7", short_games()), seed);
        assert!(!line.contains("bonus_pp"), "seed {seed}: {line}");
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "release: longer games job matches native")]
fn longer_games_job_matches_native() {
    let db = load_db();
    for (file, seed) in [("gifts-normagdala.json", 0u64), ("gifts-fennie.json", 1)] {
        let st = replay(&db, file);
        let spec = format!("{},earlycap=7", short_games());
        let (idx, v, line, _) = native(&db, &st, &spec, seed);
        let (jdx, w) = job(&db, &st, &spec, seed);
        assert_eq!(idx, jdx, "{file}: {line}");
        assert_eq!(Some(v), w, "{file}: {line}");
    }
}

#[test]
fn screening_keys_parse() {
    let h = AnyPolicy::parse_spec(&format!(
        "{BASE},endabs=4,endscreen=16,endscreenn=24,endearly=3,earlycap=7"
    ))
    .expect("spec");
    let spec = h.spec();
    for part in [
        "endabs=4",
        "endscreen=16",
        "endscreenn=24",
        "endearly=3",
        "earlycap=7",
    ] {
        assert!(
            spec.split([',', ':']).any(|p| p == part),
            "{part} in {spec}"
        );
    }
    let bare = AnyPolicy::parse_spec(BASE).expect("spec").spec();
    for key in ["endabs", "endscreen", "endscreenn", "endearly", "earlycap"] {
        assert!(!bare.contains(key), "{key} in {bare}");
        assert!(
            AnyPolicy::parse_spec(&format!("h0:nodes=8000,{key}=4")).is_err(),
            "{key} needs a race"
        );
    }
    for bad in [
        "endabs=-1",
        "endabs=61",
        "endscreen=1025",
        "endscreenn=1",
        "endearly=41",
        "endscreen=x",
        "earlycap=2",
        "earlycap=61",
    ] {
        assert!(
            AnyPolicy::parse_spec(&format!("{BASE},{bad}")).is_err(),
            "{bad}"
        );
    }
}

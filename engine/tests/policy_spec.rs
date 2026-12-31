//! Policy spec parser: strict tokens, H0 knobs, canonical `spec()`.

use arena_engine::{AnyPolicy, H0};

#[test]
fn parse_h0_params_match_fast_fields() {
    let AnyPolicy::H0(got) = AnyPolicy::parse_spec("h0:depth=2,beam=2,k=1,nodes=80").unwrap()
    else {
        panic!("expected H0");
    };
    let want = H0::fast();
    assert_eq!(got.depth, want.depth);
    assert_eq!(got.beam, want.beam);
    assert_eq!(got.node_cap, want.node_cap);
    // `H0::fast()` stores `determinizations = 0`; `k()` is `max(1, …)`.
    // The spec writes `k=1`, which is that same K.
    assert_eq!(
        got.determinizations.max(1),
        want.determinizations.max(1),
        "k / determinizations"
    );
    assert_eq!(got.depth, 2);
    assert_eq!(got.beam, 2);
    assert_eq!(got.node_cap, 80);
}

#[test]
fn spec_round_trips_five_forms() {
    for s in [
        "random",
        "first-legal",
        "h0",
        "h0-fast",
        "h0:depth=6,beam=4,k=4,nodes=2000",
    ] {
        let parsed = AnyPolicy::parse_spec(s).unwrap_or_else(|e| panic!("{s}: {e}"));
        let again = AnyPolicy::parse_spec(&parsed.spec())
            .unwrap_or_else(|e| panic!("{}: {e}", parsed.spec()));
        assert_eq!(parsed, again, "{s} → {}", parsed.spec());
        assert_eq!(
            AnyPolicy::parse_spec(&again.spec()).unwrap(),
            parsed,
            "second hop {s}"
        );
    }
}

#[test]
fn bpp_keys_parse_and_round_trip() {
    let p = AnyPolicy::parse_spec("h0:bpp1=4,bpp2=8,bppv=3").unwrap();
    let AnyPolicy::H0(ref h) = p else {
        panic!("expected H0");
    };
    assert_eq!(h.bpp1, 4);
    assert_eq!(h.bpp2, 8);
    assert_eq!(h.bppv, 3.0);
    let again = AnyPolicy::parse_spec(&p.spec()).unwrap();
    assert_eq!(p, again);
}

#[test]
fn bpp_keys_reject_out_of_range() {
    assert!(AnyPolicy::parse_spec("h0:bpp1=0").is_err());
    assert!(AnyPolicy::parse_spec("h0:bpp2=5").is_err());
    assert!(AnyPolicy::parse_spec("h0:bppv=-1").is_err());
}

#[test]
fn parse_spec_errors_name_the_token() {
    let e = AnyPolicy::parse_spec("h0:depht=2").unwrap_err();
    assert!(e.contains("depht"), "{e}");
    let e = AnyPolicy::parse_spec("h0:depth=x").unwrap_err();
    assert!(e.contains("x"), "{e}");
    let e = AnyPolicy::parse_spec("hzero").unwrap_err();
    assert!(e.contains("hzero"), "{e}");
}

#[test]
fn parse_no_longer_falls_back_to_random() {
    let err = std::panic::catch_unwind(|| AnyPolicy::parse("hzero"));
    assert!(err.is_err(), "parse must panic on unknown names");
}

#[test]
fn ocut_parses_and_round_trips() {
    assert_eq!(AnyPolicy::parse_spec("h0:ocut=0").unwrap().spec(), "h0");
    let p = AnyPolicy::parse_spec("h0:ocut=1").unwrap();
    assert_eq!(p.spec(), "h0:ocut=1");
    assert_eq!(AnyPolicy::parse_spec(&p.spec()).unwrap(), p);
    let AnyPolicy::H0(h) = AnyPolicy::parse_spec("h0:oopen=1,ocut=1").unwrap() else {
        panic!("h0");
    };
    assert!(h.ocut);
    assert_eq!(h.oopen, 1);
    assert!(AnyPolicy::parse_spec("h0:ocut=2").is_err());
}

#[test]
fn pnet_parse_errors_and_round_trip() {
    let err = AnyPolicy::parse_spec("h0:pnet=h0-policy-v1").unwrap_err();
    assert!(err.contains("k=1"), "{err}");
    let err = AnyPolicy::parse_spec("h0:k=1,pnet=h0-policy-v1").unwrap_err();
    assert!(err.contains("endpts") || err.contains("mix.value"), "{err}");
    let ok = AnyPolicy::parse_spec("h0:k=1,pnet=h0-policy-v1,endpts=h0-endpts-quick-v3")
        .unwrap_or_else(|e| panic!("{e}"));
    let AnyPolicy::H0(h) = ok else {
        panic!("h0");
    };
    assert!(h.pnet.is_some());
    assert_eq!(h.pnet_path.as_deref(), Some("h0-policy-v1"));
    let err =
        AnyPolicy::parse_spec("h0:k=2,pnet=/tmp/nope.json,endpts=h0-endpts-quick-v3").unwrap_err();
    assert!(
        err.contains("k=1") || err.contains("nope") || err.contains("pnet"),
        "{err}"
    );
    let err = AnyPolicy::parse_spec("h0:k=1,pk=4").unwrap_err();
    assert!(err.contains("pk") && err.contains("pnet"), "{err}");
    let err = AnyPolicy::parse_spec("h0:k=1,ptemp=0.5").unwrap_err();
    assert!(err.contains("ptemp") && err.contains("pnet"), "{err}");
    let err = AnyPolicy::parse_spec("h0:k=1,tknear=4").unwrap_err();
    assert!(err.contains("tknear") && err.contains("pnet"), "{err}");
    let err = AnyPolicy::parse_spec("h0:k=1,pnet=h0-policy-v1,endpts=h0-endpts-quick-v3,tknear=41")
        .unwrap_err();
    assert!(err.contains("tknear") && err.contains("range"), "{err}");
    let err = AnyPolicy::parse_spec("h0:k=1,pnet=/nope,endpts=h0-endpts-v4").unwrap_err();
    assert!(
        err.contains("mix.value")
            || err.contains("endpts")
            || err.contains("nope")
            || err.contains("pnet"),
        "{err}"
    );
    assert!(AnyPolicy::parse_spec("h0:pk=0").is_err());
    assert!(AnyPolicy::parse_spec("h0:pk=300").is_err());
    assert!(AnyPolicy::parse_spec("h0:ptemp=0").is_err());
    assert!(AnyPolicy::parse_spec("h0:ptemp=6").is_err());
}

#[test]
fn planpol_parse_errors() {
    let err = AnyPolicy::parse_spec("h0:planpol=33").unwrap_err();
    assert!(err.contains("planpol"), "{err}");
    let err = AnyPolicy::parse_spec("h0:planpoln=0").unwrap_err();
    assert!(err.contains("planpoln"), "{err}");
    let err = AnyPolicy::parse_spec("h0:planpoln=33").unwrap_err();
    assert!(err.contains("planpoln"), "{err}");
    let err = AnyPolicy::parse_spec("h0:planpolk=0").unwrap_err();
    assert!(err.contains("planpolk"), "{err}");
    let err = AnyPolicy::parse_spec("h0:planpolk=257").unwrap_err();
    assert!(err.contains("planpolk"), "{err}");
    let err = AnyPolicy::parse_spec("h0:planpol=2").unwrap_err();
    assert!(err.contains("plans") || err.contains("rounds"), "{err}");
    let err =
        AnyPolicy::parse_spec("h0:alloc=world,plans=4,rounds=2,roundbot=h0-quick-v1,planpol=2")
            .unwrap_err();
    assert!(err.contains("pnet"), "{err}");
    let err =
        AnyPolicy::parse_spec("h0:alloc=world,plans=4,rounds=2,roundbot=h0-quick-v1,planpoln=3")
            .unwrap_err();
    assert!(err.contains("planpol"), "{err}");
    let err =
        AnyPolicy::parse_spec("h0:alloc=world,plans=4,rounds=2,roundbot=h0-quick-v1,planpolk=8")
            .unwrap_err();
    assert!(err.contains("planpol"), "{err}");
    let off =
        AnyPolicy::parse_spec("h0:alloc=world,plans=4,rounds=2,roundbot=h0-quick-v1").unwrap();
    let s = off.spec();
    assert!(!s.contains("planpol="), "{s}");
    assert!(!s.contains("planpoln="), "{s}");
    assert!(!s.contains("planpolk="), "{s}");
}

#[test]
fn quiet_race_keys_round_trip_and_errors() {
    for spec in [
        "h0:alloc=world,plans=4,rounds=2,roundbot=h0-quick-v8,lostrace=1",
        "h0:alloc=world,plans=4,rounds=2,roundbot=h0-quick-v8,trim=1",
        "h0:alloc=world,plans=4,rounds=2,roundbot=h0-quick-v8,rsync=1",
        "h0:k=1,pnet=h0-policy-v3,endpts=h0-endpts-quick-v6,psync=1",
        "h0:k=1,pnet=h0-policy-v3,endpts=h0-endpts-quick-v6,psync=2",
        "h0:alloc=world,plans=4,rounds=2,roundbot=h0-quick-v9,lostrace=1,trim=1,rsync=1",
    ] {
        let parsed = AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}"));
        let printed = parsed.spec();
        let again = AnyPolicy::parse_spec(&printed).unwrap_or_else(|e| panic!("{printed}: {e}"));
        assert_eq!(parsed, again, "{spec} → {printed}");
    }
    let err = AnyPolicy::parse_spec("h0:rsync=1").unwrap_err();
    assert!(
        err.contains("rsync") && (err.contains("roundbot") || err.contains("plans")),
        "{err}"
    );
    let err = AnyPolicy::parse_spec("h0:alloc=world,plans=4,rsync=1").unwrap_err();
    assert!(
        err.contains("rsync") && (err.contains("roundbot") || err.contains("rounds")),
        "{err}"
    );
    let err = AnyPolicy::parse_spec("h0:psync=1").unwrap_err();
    assert!(err.contains("psync") && err.contains("pnet"), "{err}");
    assert!(AnyPolicy::parse_spec("h0:lostrace=2").is_err());
    assert!(AnyPolicy::parse_spec("h0:trim=2").is_err());
    assert!(AnyPolicy::parse_spec("h0:rsync=2").is_err());
    assert!(AnyPolicy::parse_spec("h0:psync=3").is_err());
    let off = AnyPolicy::parse_spec("h0").unwrap();
    let s = off.spec();
    assert!(!s.contains("lostrace="), "{s}");
    assert!(!s.contains("trim="), "{s}");
    assert!(!s.contains("rsync="), "{s}");
    assert!(!s.contains("psync="), "{s}");
}

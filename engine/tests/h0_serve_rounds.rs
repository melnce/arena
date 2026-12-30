//! Served Full / Max `plans` / `rounds`: built-ins only, no files.

use arena_engine::{
    AnyPolicy, BUILTIN_ENDPTS_V7_NAME, BUILTIN_HAND_V2_NAME, BUILTIN_QUICK_V8_NAME,
    BUILTIN_QUICK_V9_NAME, H0,
};

/// `py/serve.py` `DEFAULT_STRONG`.
const DEFAULT_STRONG: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1";
/// `py/serve.py` `DEFAULT_MAX`.
const DEFAULT_MAX: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=96,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=20,endcost=0.00005,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=32,endearly=3,lostrace=1,trim=1,rsync=1";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

#[test]
fn served_strong_parses_builtins_only() {
    let h = parse_h0(DEFAULT_STRONG);
    assert_eq!(h.determinizations, 4);
    assert_eq!(h.plans, 24);
    assert_eq!(h.planw, 4);
    assert_eq!(h.planin, 30.0);
    assert_eq!(h.rounds, 3);
    assert_eq!(h.roundavg_from, 4);
    assert_eq!(h.roundavg_to, 4);
    assert_eq!(h.roundw, 32);
    assert_eq!(h.roundp, 24);
    assert_eq!(h.roundin, 30.0);
    assert_eq!(h.oopen, 1);
    assert_eq!(h.node_cap, 8_000);
    assert_eq!(h.endw, 4096);
    assert_eq!(h.endp, 12);
    assert_eq!(h.endpk, 8);
    assert_eq!(h.endcap, 5);
    assert!((h.endsd - 27.0).abs() < 1e-6);
    assert!((h.endcost - 0.0002).abs() < 1e-6);
    assert!(h.lostrace);
    assert!(h.trim);
    assert!(h.rsync);
    assert!(!h.planadapt);
    assert!(!h.planadapt_chance);
    assert_eq!(h.beam, 12);
    assert_eq!(h.depth, 10);
    assert!((h.roundown - 0.4).abs() < 1e-6);
    assert_eq!(h.endpts_path.as_deref(), Some(BUILTIN_ENDPTS_V7_NAME));
    assert_eq!(h.hand_path.as_deref(), Some(BUILTIN_HAND_V2_NAME));
    assert_eq!(h.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V9_NAME));
    assert_eq!(h.planbot_path.as_deref(), Some(BUILTIN_QUICK_V8_NAME));
    assert!(h.planrace);
    assert_eq!(h.planpol, 8);
    assert!(h.roundline);
    assert!(h.planfirst);
    assert!(h.planbonus);
    assert_eq!(h.planvar, 3);
    assert_eq!(h.planvarof, 2);
    assert_eq!(h.planvarp, 24);
    assert!((h.planvarin - 60.0).abs() < 1e-6);
    assert!(
        h.endpts.is_some(),
        "endpts table must load from the built-in"
    );
    assert!(h.hand.is_some(), "hand table must load from the built-in");
    let printed = AnyPolicy::H0(h).spec();
    assert!(
        !printed.contains('/') || printed.contains("roundshare="),
        "printed spec must not be a filesystem path: {printed}"
    );
    assert!(!printed.contains(".json"), "{printed}");
    assert!(!printed.contains(".txt"), "{printed}");
    assert!(printed.contains("roundline=1"), "{printed}");
    assert!(!printed.contains("planadapt="), "{printed}");
    assert!(printed.contains("endw=4096"), "{printed}");
    assert!(printed.contains("endcost=0.0002"), "{printed}");
    assert!(printed.contains("roundavg=4-4"), "{printed}");
    assert!(printed.contains("endcap=5"), "{printed}");
    assert!(printed.contains("endsd=27"), "{printed}");
    assert!(printed.contains("endpk=8"), "{printed}");
    assert!(printed.contains("lostrace=1"), "{printed}");
    assert!(printed.contains("trim=1"), "{printed}");
    assert!(printed.contains("rsync=1"), "{printed}");
}

#[test]
fn served_max_parses_builtins_only() {
    let h = parse_h0(DEFAULT_MAX);
    assert_eq!(h.determinizations, 4);
    assert_eq!(h.plans, 24);
    assert_eq!(h.planw, 4);
    assert_eq!(h.planin, 30.0);
    assert_eq!(h.rounds, 3);
    assert_eq!(h.roundavg_from, 4);
    assert_eq!(h.roundavg_to, 4);
    assert_eq!(h.roundw, 96);
    assert_eq!(h.roundp, 24);
    assert_eq!(h.roundin, 30.0);
    assert_eq!(h.oopen, 1);
    assert_eq!(h.node_cap, 8_000);
    assert_eq!(h.beam, 12);
    assert_eq!(h.depth, 10);
    assert!((h.roundown - 0.4).abs() < 1e-6);
    assert_eq!(h.roundshare, [0.9, 0.9, 0.9, 0.9, 0.9]);
    assert_eq!(h.endw, 4096);
    assert_eq!(h.endp, 20);
    assert_eq!(h.endpk, 8);
    assert_eq!(h.endcap, 5);
    assert_eq!(h.endscreen, 32);
    assert!((h.endsd - 27.0).abs() < 1e-6);
    assert!((h.endcost - 0.00005).abs() < 1e-8);
    assert!(h.lostrace);
    assert!(h.trim);
    assert!(h.rsync);
    assert_eq!(h.planpol, 8);
    assert!(h.planrace);
    assert_eq!(h.endpts_path.as_deref(), Some(BUILTIN_ENDPTS_V7_NAME));
    assert_eq!(h.hand_path.as_deref(), Some(BUILTIN_HAND_V2_NAME));
    assert_eq!(h.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V9_NAME));
    assert_eq!(h.planbot_path.as_deref(), Some(BUILTIN_QUICK_V8_NAME));
    assert!(!h.planadapt);
    assert!(!h.planadapt_chance);
    assert!(h.roundline);
    assert!(h.planfirst);
    assert!(h.planbonus);
    assert_eq!(h.planvar, 3);
    assert_eq!(h.planvarof, 2);
    assert!(
        h.endpts.is_some(),
        "endpts table must load from the built-in"
    );
    assert!(h.hand.is_some(), "hand table must load from the built-in");
    let printed = AnyPolicy::H0(h).spec();
    assert!(
        !printed.contains('/') || printed.contains("roundshare="),
        "printed spec must not be a filesystem path: {printed}"
    );
    assert!(!printed.contains(".json"), "{printed}");
    assert!(!printed.contains(".txt"), "{printed}");
    assert!(printed.contains("roundline=1"), "{printed}");
    assert!(printed.contains("planpol=8"), "{printed}");
    assert!(printed.contains("okcheck=32"), "{printed}");
    assert!(printed.contains("endw=4096"), "{printed}");
    assert!(printed.contains("endcost=0.00005"), "{printed}");
    assert!(printed.contains("lostrace=1"), "{printed}");
    assert!(printed.contains("trim=1"), "{printed}");
    assert!(printed.contains("rsync=1"), "{printed}");
    assert!(!printed.contains("planadapt="), "{printed}");
    assert!(printed.contains("endpk=8"), "{printed}");
    assert!(printed.contains("roundavg=4-4"), "{printed}");
    assert!(printed.contains("endcap=5"), "{printed}");
    assert!(printed.contains("endsd=27"), "{printed}");
    assert!(printed.contains("roundw=96"), "{printed}");
    assert!(printed.contains("endscreen=32"), "{printed}");
    assert!(!printed.contains("roundk="), "{printed}");
}

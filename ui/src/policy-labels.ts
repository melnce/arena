/** Visible bot-policy labels (values unchanged). Shared by UI and Playwright tests. */

export const POLICY_STRONG_H0 = "h0:nodes=6000";
export const POLICY_CHEAT_H0 = "h0:nodes=6000,info=all";
export const CUSTOM_SPEC_MENU_VALUE = "__custom_spec__";

/** localStorage form for the served Full strength menu entry (survives spec changes). */
export const STORED_SERVED_STRONG = "served:strong";
/** localStorage form for the served Max menu entry (survives spec changes). */
export const STORED_SERVED_MAX = "served:max";
/** localStorage form for the served cheater Full strength menu entry. */
export const STORED_SERVED_CHEAT = "served:cheat";

/** Wall-time bound used in the Max menu label and tooltip (Part D, rounded up). */
export const MAX_TURN_SECONDS = 40;

export const MAX_POLICY_LABEL =
  `Max (slower, up to about ${MAX_TURN_SECONDS} seconds per turn)`;

export const MAX_TIME_HINT =
  `Slower than Full strength; may use up to about ${MAX_TURN_SECONDS} seconds of wall time per turn.`;

/** Specs served until `ocut=1` landed on DEFAULT_*. Saved menu choices map to the current strings. */
export const FORMER_SERVED_STRONG =
  "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,xrules=thestae1+pp4+keep1+combo3";
/** Spec served as Full strength after `ocut=1` and until `plans`/`rounds`. */
export const FORMER_SERVED_STRONG_OCUT =
  "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,xrules=thestae1+pp4+keep1+combo3";
export const FORMER_SERVED_MAX =
  "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=3,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,hres=1600,bestof=2,xrules=thestae1+pp4+keep1+combo3";
/** Spec served as Max after `ocut=1` and until `plans`/`rounds`. */
export const FORMER_SERVED_MAX_BESTOF =
  "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=3,ocut=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,hres=1600,bestof=2,xrules=thestae1+pp4+keep1+combo3";
export const FORMER_SERVED_CHEAT =
  "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,osteps=12,net=h0-value-v106";
/** Spec served as Full strength with plans/rounds until v107. */
export const FORMER_SERVED_STRONG_ROUNDS =
  "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v2,hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v1";
/** Spec served as Max with plans/rounds until v107. */
export const FORMER_SERVED_MAX_ROUNDS =
  "h0:horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v2,hand=h0-hand-v1,beam=12,depth=10,nodes=1024000,plans=24,planw=32,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=128,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v1";
/** Spec served as cheat Full strength after `ocut=1` until v107. */
export const FORMER_SERVED_CHEAT_OCUT =
  "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v106";
/** Spec served as Full strength with v107 until v108. */
export const FORMER_SERVED_STRONG_V107 =
  "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v107,mull=leaf,mulls=256,mullcards=h0-mullcards-v2,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v3,hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v2";
/** Spec served as Max with v107 until v108. */
export const FORMER_SERVED_MAX_V107 =
  "h0:horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v107,mull=leaf,mulls=256,mullcards=h0-mullcards-v2,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v3,hand=h0-hand-v1,beam=12,depth=10,nodes=1024000,plans=24,planw=32,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=128,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v2";
/** Spec served as cheat Full strength with v107 until v108. */
export const FORMER_SERVED_CHEAT_V107 =
  "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v107";
/** Spec served as Full strength with v108 until more plans / hand-v2. */
export const FORMER_SERVED_STRONG_V108 =
  "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v3";
/** Spec served as Max with v108 until more plans / hand-v2. */
export const FORMER_SERVED_MAX_V108 =
  "h0:horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v1,beam=12,depth=10,nodes=1024000,plans=24,planw=32,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=128,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v3";
/** Spec served as Full strength with more plans / hand-v2 / h0-quick-v4 until the policy-network race. */
export const FORMER_SERVED_STRONG_PLANS =
  "h0:nodes=256000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,beam=12,depth=10,plans=24,planw=16,planin=20,planoopen=3,planhres=1600,rounds=2,roundw=128,roundp=12,roundin=20,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundown=0.4,roundbot=h0-quick-v4,roundline=1,planfirst=1,planbonus=1,planvar=1,planvarp=8,planbot=h0-quick-v4";
/** Spec served as Max with more plans / hand-v2 / h0-quick-v4 until the policy-network race. */
export const FORMER_SERVED_MAX_PLANS =
  "h0:nodes=1024000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,beam=12,depth=10,plans=40,planw=16,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=192,roundp=32,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundown=0.4,roundbot=h0-quick-v4,roundk=2.2,roundline=1,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v4";
/** Spec served as Full strength with the policy-network race until the kill check. */
export const FORMER_SERVED_STRONG_RACE =
  "h0:nodes=32000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=16,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=256,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8";
/** Spec served as Max with the policy-network race until the kill check. */
export const FORMER_SERVED_MAX_RACE =
  "h0:nodes=256000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=16,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=1024,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=512,endp=8";
/** Spec served as Full strength with the kill check until games to the end. */
export const FORMER_SERVED_STRONG_OKCHECK =
  "h0:nodes=32000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=16,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=256,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32";
/** Spec served as Max with the kill check until games to the end. */
export const FORMER_SERVED_MAX_OKCHECK =
  "h0:nodes=256000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=16,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=1024,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=512,endp=8,okcheck=32";
/** Spec served as Full strength with games to the end until fewer practice games. */
export const FORMER_SERVED_STRONG_ENDGAMES =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=2048,endp=12,endcost=0.0005,endpk=4";
/** Spec served as Max with games to the end until fewer practice games. */
export const FORMER_SERVED_MAX_ENDGAMES =
  "h0:nodes=64000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=4096,endp=16,okcheck=32,endcost=0.0003,endpk=4";
/** Spec served as Full strength with fewer practice games until set 11. */
export const FORMER_SERVED_STRONG_FEWER =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=1024,endp=12,endcost=0.001,endpk=4";
/** Spec served as Max with fewer practice games until set 11. */
export const FORMER_SERVED_MAX_FEWER =
  "h0:nodes=64000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=1024,endp=16,okcheck=32,endcost=0.001,endpk=4";
/** Spec served as cheat Full strength with v108 until set 11. */
export const FORMER_SERVED_CHEAT_V108 =
  "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v108";
/** Spec served as Full strength with set-11 nets until the extra Spellboost zone. */
export const FORMER_SERVED_STRONG_SET11 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v110,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v5,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v6,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v6,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=1024,endp=12,endcost=0.001,endpk=4";
/** Spec served as Max with set-11 nets until the extra Spellboost zone. */
export const FORMER_SERVED_MAX_SET11 =
  "h0:nodes=64000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v110,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v5,hand=h0-hand-v2,plans=24,planw=4,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v6,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v6,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=1024,endp=16,okcheck=32,endcost=0.001,endpk=4";
/** Spec served as cheat Full strength with set-11 nets until the extra Spellboost zone. */
export const FORMER_SERVED_CHEAT_SET11 =
  "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v110";
/** Spec served as Full strength with the extra Spellboost zone until the million-game nets. */
export const FORMER_SERVED_STRONG_V111 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v111,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v6,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v7,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v7,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=1024,endp=12,endcost=0.001,endpk=4";
/** Spec served as Max with the extra Spellboost zone until the million-game nets. */
export const FORMER_SERVED_MAX_V111 =
  "h0:nodes=64000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v111,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v6,hand=h0-hand-v2,plans=24,planw=4,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v7,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v7,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=1024,endp=16,okcheck=32,endcost=0.001,endpk=4";
/** Spec served as cheat Full strength with the extra Spellboost zone until the million-game nets. */
export const FORMER_SERVED_CHEAT_V111 =
  "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v111";
/** Spec served as Full strength with the million-game nets until quieter races. */
export const FORMER_SERVED_STRONG_V112 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v8,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=1024,endp=12,endcost=0.001,endpk=4";
/** Spec served as Max with the million-game nets until quieter races. */
export const FORMER_SERVED_MAX_V112 =
  "h0:nodes=64000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v8,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=1024,endp=16,okcheck=32,endcost=0.001,endpk=4";
/** Spec served as Full strength with quieter races until early-turn games to the end. */
export const FORMER_SERVED_STRONG_V113 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0003,endpk=4,lostrace=1,trim=1,rsync=1";
/** Spec served as Max with quieter races until early-turn games to the end. */
export const FORMER_SERVED_MAX_V113 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=16,endcost=0.00015,endpk=4,lostrace=1,trim=1,rsync=1";
/** Spec served as Full strength with early-turn games to the end until drawing first. */
export const FORMER_SERVED_STRONG_V114 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0003,endpk=4,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1";
/** Spec served as Max with early-turn games to the end until drawing first. */
export const FORMER_SERVED_MAX_V114 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=16,endcost=0.00015,endpk=4,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1";
/** Spec served as Full strength with drawing first until shorter test games. */
export const FORMER_SERVED_STRONG_V115 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0003,endpk=4,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1";
/** Spec served as Max with drawing first until shorter test games. */
export const FORMER_SERVED_MAX_V115 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=16,endcost=0.00015,endpk=4,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1";
/** Spec served as Full strength with shorter test games until the best opening swaps were played on. */
export const FORMER_SERVED_STRONG_V116 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1";
/** Spec served as Max with shorter test games until the best opening swaps were played on. */
export const FORMER_SERVED_MAX_V116 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=96,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=20,endcost=0.00005,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=32,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1";
/** Spec served as Full strength with the opening swaps played on until lines that decide after a draw. */
export const FORMER_SERVED_STRONG_V117 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=256,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1";
/** Spec served as Max with the opening swaps played on until lines that decide after a draw. */
export const FORMER_SERVED_MAX_V117 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=512,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=96,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=20,endcost=0.00005,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=32,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1";
/** Spec served as Full strength with lines that decide after a draw until longer test games in the first three turns. */
export const FORMER_SERVED_STRONG_V118 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=256,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1,planopen=1";
/** Spec served as Max with lines that decide after a draw until longer test games in the first three turns. */
export const FORMER_SERVED_MAX_V118 =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=512,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=96,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=20,endcost=0.00005,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=32,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1,planopen=1";

export function resolveStoredBotPolicy(
  stored: string | null,
  allowed: Set<string>,
  servedStrong: string,
  servedMax: string,
  servedCheat: string,
  fallback: string,
): string {
  if (stored === STORED_SERVED_STRONG) return servedStrong;
  if (stored === STORED_SERVED_MAX) return servedMax;
  if (stored === STORED_SERVED_CHEAT) return servedCheat;
  if (
    stored === FORMER_SERVED_STRONG ||
    stored === FORMER_SERVED_STRONG_OCUT ||
    stored === FORMER_SERVED_STRONG_ROUNDS ||
    stored === FORMER_SERVED_STRONG_V107 ||
    stored === FORMER_SERVED_STRONG_V108 ||
    stored === FORMER_SERVED_STRONG_PLANS ||
    stored === FORMER_SERVED_STRONG_RACE ||
    stored === FORMER_SERVED_STRONG_OKCHECK ||
    stored === FORMER_SERVED_STRONG_ENDGAMES ||
    stored === FORMER_SERVED_STRONG_FEWER ||
    stored === FORMER_SERVED_STRONG_SET11 ||
    stored === FORMER_SERVED_STRONG_V111 ||
    stored === FORMER_SERVED_STRONG_V112 ||
    stored === FORMER_SERVED_STRONG_V113 ||
    stored === FORMER_SERVED_STRONG_V114 ||
    stored === FORMER_SERVED_STRONG_V115 ||
    stored === FORMER_SERVED_STRONG_V116 ||
    stored === FORMER_SERVED_STRONG_V117 ||
    stored === FORMER_SERVED_STRONG_V118
  ) {
    return servedStrong;
  }
  if (
    stored === FORMER_SERVED_MAX ||
    stored === FORMER_SERVED_MAX_BESTOF ||
    stored === FORMER_SERVED_MAX_ROUNDS ||
    stored === FORMER_SERVED_MAX_V107 ||
    stored === FORMER_SERVED_MAX_V108 ||
    stored === FORMER_SERVED_MAX_PLANS ||
    stored === FORMER_SERVED_MAX_RACE ||
    stored === FORMER_SERVED_MAX_OKCHECK ||
    stored === FORMER_SERVED_MAX_ENDGAMES ||
    stored === FORMER_SERVED_MAX_FEWER ||
    stored === FORMER_SERVED_MAX_SET11 ||
    stored === FORMER_SERVED_MAX_V111 ||
    stored === FORMER_SERVED_MAX_V112 ||
    stored === FORMER_SERVED_MAX_V113 ||
    stored === FORMER_SERVED_MAX_V114 ||
    stored === FORMER_SERVED_MAX_V115 ||
    stored === FORMER_SERVED_MAX_V116 ||
    stored === FORMER_SERVED_MAX_V117 ||
    stored === FORMER_SERVED_MAX_V118
  ) {
    return servedMax;
  }
  if (
    stored === FORMER_SERVED_CHEAT ||
    stored === FORMER_SERVED_CHEAT_OCUT ||
    stored === FORMER_SERVED_CHEAT_V107 ||
    stored === FORMER_SERVED_CHEAT_V108 ||
    stored === FORMER_SERVED_CHEAT_SET11 ||
    stored === FORMER_SERVED_CHEAT_V111
  ) {
    return servedCheat;
  }
  if (stored && allowed.has(stored)) return stored;
  if (
    stored &&
    !allowed.has(stored) &&
    stored.startsWith("h0:") &&
    stored.includes("alloc=world") &&
    stored.includes("threads=")
  ) {
    return stored.includes("info=all") ? servedCheat : servedStrong;
  }
  return fallback;
}

export function formatThousands(n: number): string {
  return n.toString().replace(/\B(?=(\d{3})+(?!\d))/g, " ");
}

export function fullStrengthPolicyLabel(spec: string, seesHand: boolean): string {
  const m = spec.match(/nodes=(\d+)/);
  const base = seesHand ? "Full strength, sees your hand" : "Full strength";
  if (!m) return base;
  return `${base} — ${formatThousands(Number(m[1]))} nodes`;
}

export function servedFullStrengthTitle(spec: string): string {
  return `The full-strength bot from py/serve.py: ${spec}. A PC's local server may run another version; its badge shows which.`;
}

/** Wall-time hint for the Full strength menu tooltip (rounded up to 10 s from 8-worker timing). */
export const FULL_STRENGTH_TIME_HINT =
  "May use up to about 40 seconds of wall time per turn.";

const PLAN_FOLLOW_KEYS = new Set([
  "bestof",
  "bestofk",
  "bestofre",
  "plans",
  "planw",
  "planin",
  "planoopen",
  "planhres",
  "rounds",
  "roundw",
  "roundp",
  "roundin",
  "roundshare",
  "roundn0",
  "roundk",
  "rounddrop",
  "roundeps",
  "roundsd",
  "roundgrow",
  "roundown",
  "roundavg",
  "endw",
  "endp",
  "endcost",
  "endsys",
  "endsd",
  "endnodes",
  "endcap",
  "planadapt",
  "planfirst",
  "planbonus",
  "planpol",
  "planpoln",
  "planpolk",
  "planvar",
  "planvarof",
  "planvarp",
  "planvarin",
  "planrace",
  "vardraw",
  "drawfirst",
  "planopen",
  "planbot",
  "roundline",
  "roundbot",
  "finbot",
  "mulldeals",
  "okcheck",
  "oknodes",
  "oknear",
  "endpk",
  "endabs",
  "endscreen",
  "endscreenn",
  "endearly",
  "earlycap",
  "lostrace",
  "rsync",
]);

/** Drop `bestof*` / `plans*` / `rounds*` so a fallback stays a plain search. Same keys as `py/serve.py`. */
export function stripPlanFollowKeys(spec: string): string {
  const s = spec.trim();
  if (s === "h0" || !s.startsWith("h0:")) return s;
  const kept = s
    .slice(3)
    .split(",")
    .map((p) => p.trim())
    .filter((p) => p.length > 0)
    .filter((p) => !PLAN_FOLLOW_KEYS.has(p.split("=")[0] ?? ""));
  return kept.length === 0 ? "h0" : `h0:${kept.join(",")}`;
}

export function policyOptionLabel(
  value: string,
  servedStrong: string,
  servedMax: string,
  servedCheat: string,
): string {
  switch (value) {
    case "random":
      return "Random moves";
    case "first-legal":
      return "First legal move";
    case "h0":
      return "Quick — 2 000 nodes";
    case POLICY_STRONG_H0:
      return "Medium — 6 000 nodes";
    case POLICY_CHEAT_H0:
      return "Medium, sees your hand — 6 000 nodes";
    case servedStrong:
      return "Full strength";
    case servedMax:
      return MAX_POLICY_LABEL;
    case servedCheat:
      return fullStrengthPolicyLabel(servedCheat, true);
    case CUSTOM_SPEC_MENU_VALUE:
      return "Custom spec…";
    default:
      if (value.startsWith("h0:")) return `Custom: ${value}`;
      return value;
  }
}

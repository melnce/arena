/**
 * Review after each game: the served Full strength string from `py/serve.py`.
 */
export const REVIEW_SPEC =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planadapt=2,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=2048,endp=12,endcost=0.0005,endpk=4";

/** Engine `Action::EndTurn` as the look/rounds plan JSON. */
export const END_TURN_PLAN_JSON = '[{"t":"EndTurn"}]';

/** Mix salt so the look seed is never the decision seed. */
export const REVIEW_VALUE_SALT = 0x52455649;

const DEFAULT_ROUNDSHARE = [0.65, 0.85, 0.45, 0.75, 0.7];

export type ReviewLookKeys = {
  planw: number;
  roundw: number;
  roundn0: number;
  roundshare: number[];
  wv: number;
};

function specBody(spec: string): string {
  if (spec === "h0") return "";
  if (spec.startsWith("h0:")) return spec.slice(3);
  return spec;
}

function specNum(spec: string, key: string, fallback: number): number {
  const m = new RegExp(`(?:^|,)${key}=([^,]+)`).exec(specBody(spec));
  if (!m) return fallback;
  const n = Number(m[1]);
  return Number.isFinite(n) ? n : fallback;
}

export function parseReviewLook(spec: string): ReviewLookKeys {
  const shareRaw = /(?:^|,)roundshare=([^,]+)/.exec(specBody(spec))?.[1];
  let roundshare = DEFAULT_ROUNDSHARE.slice();
  if (shareRaw) {
    const parts = shareRaw.split("/").map(Number);
    if (parts.length === 5 && parts.every((n) => Number.isFinite(n))) {
      roundshare = parts;
    }
  }
  return {
    planw: Math.max(1, specNum(spec, "planw", 16) | 0),
    roundw: Math.max(1, specNum(spec, "roundw", 192) | 0),
    roundn0: specNum(spec, "roundn0", 8),
    roundshare,
    wv: specNum(spec, "wv", 80),
  };
}

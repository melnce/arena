/**
 * Review bot: the narrow new bot that beat the site's Max at a quarter of its
 * time. Lives in UI code only — not `py/serve.py`, so served strings stay put.
 */
export const REVIEW_SPEC =
  "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v2,hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v1";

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
    planw: Math.max(1, specNum(spec, "planw", 24) | 0),
    roundw: Math.max(1, specNum(spec, "roundw", 64) | 0),
    roundn0: specNum(spec, "roundn0", 8),
    roundshare,
    wv: specNum(spec, "wv", 80),
  };
}

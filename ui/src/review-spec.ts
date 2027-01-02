/**
 * Review after each game: the served Full strength string from `py/serve.py`.
 */
export const REVIEW_SPEC =
  "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=256,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1,planopen=1,earlycap=7";

/** Mix salt so the deals a decision is valued in are never those it was made in. */
export const REVIEW_VALUE_SALT = 0x52455649;

/**
 * Who judges both lines: the same bot, but when luck has spoken it may finish a turn differently, as anyone would
 * in a match (`planadapt=2`), whatever the served string says. `endcap` and `endsd` come off so the deals go on
 * to a winner (or forty half-turns), as today. Only in the first three turns they stop after seven half-turns
 * (`earlycap`): there the networks' word tells more than how quick bots end such a long game. `planopen` comes off
 * because both turns are whole ones here.
 */
export function judgeSpec(bot: string): string {
  return `${bot.replace(/,(planadapt|endcap|endsd|planopen)=[^,]+/g, "")},planadapt=2`;
}

/**
 * The judge for a line with luck in it. After a drawn card or a random hit the rest of the line is only a guess.
 * `judgeSpec` finishes such a turn in no time, and that makes the line look up to 25 % worse than it is. Here a bot
 * that thinks finishes it (`finbot` in `docs/engine-api.md`), seconds for each new hand or field that luck deals it.
 */
export function thinkingJudgeSpec(bot: string): string {
  return `${judgeSpec(bot)},finbot=h0-finish-v1`;
}

/**
 * In how many deals the two lines of a decision are played on: so many, then twice as many, until it is clear, there
 * are the `most`, or it has taken `ms` milliseconds. `games` go into each, one if nothing is said.
 */
export type Deals = { first: number; most: number; games?: number; ms?: number };

/** `thinking`: the deals of `thinkingJudgeSpec`. */
export type ReviewEffort = { spec: string; deals: Deals; thinking?: Deals };

export const FULL_REVIEW: ReviewEffort = {
  spec: REVIEW_SPEC,
  deals: { first: 64, most: 2048 },
  // The engine decides how many games it plays after a turn that has been thought about (`GAMES` in `finish.rs`).
  thinking: { first: 8, most: 128, games: 16, ms: 60_000 },
};

/** For tests: the bot plays the swaps of its opening hand on in sixteen deals only. */
export const QUICK_OPENING_SPEC = REVIEW_SPEC.replace(/mulldeals=\d+/, "mulldeals=16");

/** For tests that are not about how well it judges. */
export const QUICK_REVIEW: ReviewEffort = {
  spec: "h0:nodes=800,k=2,alloc=world,threads=1,horizon=1,deal=block,tt=0,plans=4,planw=4,planin=12,rounds=2,roundw=8,roundp=8,roundin=12,roundbot=h0-quick-v8,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8",
  deals: { first: 16, most: 16 },
};

/** What a smaller bot has from Full strength, so that new networks and tables are new ones there too. */
const asFull = (...keys: string[]): string[] => keys.flatMap((key) => new RegExp(`\\b${key}=[^,]+`).exec(REVIEW_SPEC) ?? []);

/**
 * Who plays a lost deal out, on both sides, to say how often the bot wins it (`ui/v2/src/model/odds.ts`): a small bot with
 * the networks of Full strength. A match takes it about a second on one core, Full strength four minutes. It looks at the
 * opening hand as Full strength does, only without playing it on, and sends back the same cards in 84 of 120 hands.
 */
export const DEAL_SPEC = [
  "h0:nodes=60,horizon=3,k=1,tkill=200,tkroll=1,hbcheck=0,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=60",
  ...asFull("order", "oorder", "oopen", "ocut", "onext", "deal", "net", "mull", "mulls", "mullcards", "osteps", "xrules", "hand"),
  "plans=4,planw=2,planin=8,planoopen=3,planhres=0,rounds=2,roundw=4,roundp=4,roundin=20",
  ...asFull("roundshare", "roundbot", "roundown"),
  "roundn0=4,beam=2,depth=10,endpts=h0-endpts-quick-v6,planfirst=0,planbonus=1,planvar=0,roundline=1,rounddrop=0.1,roundeps=0.3,roundgrow=1,pnet=h0-policy-v3,pk=64,rsync=1",
].join(",");

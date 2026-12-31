//! Extra plan-list kinds: `planfirst`, `planbonus`, `planvar` (default off).
#![allow(clippy::too_many_arguments)]

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use arena_engine::{
    acting_player, apply, apply_plan, deal_plan_world, decode_engine_action, from_neutral, hash,
    kill_det, kill_roll, legal_actions, local_plan_lines, new_game, plan_legal_in_world0,
    plans_look_world, policy_rng, rounds_look_world, world, Action, AnyPolicy, AttackTargetJson,
    CardDb, CardId, ChooseOptionJson, First, GameConfig, GameRng, H0Job, JobStep, LeaderWord,
    NeutralAction, OpeningHands, Phase, Pick, PickChose, PickWhat, PlayerId, Policy, State,
    WorldOutcome, H0,
};
use serde_json::Value;

mod common;
use common::*;

const DEFAULT_STRONG: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=256,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1";

/// Former Full strength (`DEFAULT_STRONG` before PR #267): kept because position P1 needs a local
/// `planvar` change only when policy-network lines (`planpol=8`) are not already in the plan list.
const FORMER_STRONG: &str = "h0:nodes=256000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,beam=12,depth=10,plans=24,planw=16,planin=20,planoopen=3,planhres=1600,rounds=2,roundw=128,roundp=12,roundin=20,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundown=0.4,roundbot=h0-quick-v4,roundline=1,planfirst=1,planbonus=1,planvar=1,planvarp=8,planbot=h0-quick-v4";

const MERGE_WORLDS: u32 = 4;
const WORLD_OF_GAMES: &str = "10503210";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn positions_path() -> std::path::PathBuf {
    crate_dir().join("tests/data/plan_lines_positions.txt")
}

fn parse_deck(s: &str) -> Vec<CardId> {
    let mut out = Vec::new();
    for part in s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (id, n) = match part.split_once('x') {
            Some((id, n)) => (id, n.parse::<usize>().expect("count")),
            None => (part, 1),
        };
        let cid = CardId::parse(id).unwrap_or_else(|| panic!("bad id {id}"));
        out.extend(std::iter::repeat_n(cid, n));
    }
    out
}

fn parse_hand(s: &str) -> Vec<CardId> {
    s.split(',')
        .filter(|p| !p.is_empty())
        .map(|id| CardId::parse(id.trim()).unwrap_or_else(|| panic!("bad hand id {id}")))
        .collect()
}

fn parse_picks(s: &str) -> Vec<Pick> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split(',')
        .filter(|x| !x.is_empty())
        .map(|x| {
            let b = x.as_bytes();
            if b[0] == b't' {
                let chose = match b.get(1).copied() {
                    Some(b's') => format!("slot:{}", &x[2..]),
                    Some(b'h') => format!("hand:{}", &x[2..]),
                    Some(b'L') => format!("leader:{}", &x[2..]),
                    _ => x[1..].to_string(),
                };
                Pick {
                    what: PickWhat::RandomTarget,
                    among: None,
                    chose: PickChose::Id(chose),
                    copy: None,
                }
            } else if b[0] == b'm' {
                Pick {
                    what: PickWhat::MultisetPick,
                    among: None,
                    chose: PickChose::Id(x[1..].to_string()),
                    copy: None,
                }
            } else if b[0] == b'r' {
                Pick {
                    what: PickWhat::Reanimate,
                    among: None,
                    chose: PickChose::Id(x[1..].to_string()),
                    copy: None,
                }
            } else {
                Pick {
                    what: PickWhat::Draw,
                    among: None,
                    chose: PickChose::Id(x.to_string()),
                    copy: None,
                }
            }
        })
        .collect()
}

fn parse_token(tok: &str, player: &str) -> (NeutralAction, Vec<Pick>) {
    let (body, picks) = match tok.split_once('+') {
        Some((a, r)) => (a, parse_picks(r)),
        None => (tok, Vec::new()),
    };
    let p = player.to_string();
    let k = body.as_bytes()[0];
    let v = &body[1..];
    let neu = match k {
        b'M' => {
            let mut swap = [false; 4];
            for (i, c) in v.chars().take(4).enumerate() {
                swap[i] = c == '1';
            }
            NeutralAction::Mulligan { player: p, swap }
        }
        b'P' => {
            let (h, c) = v.split_once(':').expect("play");
            NeutralAction::Play {
                player: p,
                hand_pos: h.parse().expect("hand"),
                card: c.to_string(),
            }
        }
        b'A' => {
            let (s, g) = v.split_once('>').expect("attack");
            NeutralAction::Attack {
                player: p,
                attacker_slot: s.parse().expect("slot"),
                target: if g == "L" {
                    AttackTargetJson::Leader(LeaderWord::Leader)
                } else {
                    AttackTargetJson::Slot {
                        slot: g.parse().expect("tgt"),
                    }
                },
            }
        }
        b'E' | b'S' => NeutralAction::Evolve {
            player: p,
            slot: v.parse().expect("evo slot"),
            super_evolve: k == b'S',
        },
        b'G' => NeutralAction::Engage {
            player: p,
            slot: v.parse().expect("engage"),
        },
        b'F' => NeutralAction::Fuse {
            player: p,
            host_pos: v.parse().expect("fuse"),
            partner_pos: Vec::new(),
        },
        b'B' => NeutralAction::BonusPp { player: p },
        b'K' => NeutralAction::Confirm { player: p },
        b'T' => NeutralAction::EndTurn { player: p },
        b'?' => {
            let z = &v[1..];
            let option = match v.as_bytes()[0] {
                b'm' => ChooseOptionJson::Mode {
                    mode: z.parse().expect("mode"),
                },
                b'L' => ChooseOptionJson::Leader(LeaderWord::Leader),
                b's' => {
                    let last = z.chars().last();
                    if last == Some('a') || last == Some('b') {
                        ChooseOptionJson::Slot {
                            player: Some(z[z.len() - 1..].to_string()),
                            slot: z[..z.len() - 1].parse().expect("slot"),
                        }
                    } else {
                        ChooseOptionJson::Slot {
                            player: None,
                            slot: z.parse().expect("slot"),
                        }
                    }
                }
                _ => {
                    let (c, h) = z
                        .split_once('@')
                        .map(|(c, h)| (c, Some(h)))
                        .unwrap_or((z, None));
                    match h {
                        Some(hp) => ChooseOptionJson::HandCard {
                            card: c.to_string(),
                            hand_pos: hp.parse().expect("hand_pos"),
                        },
                        None => ChooseOptionJson::Card {
                            card: c.to_string(),
                        },
                    }
                }
            };
            NeutralAction::Choose { player: p, option }
        }
        other => panic!("unknown token {tok} ({other})"),
    };
    (neu, picks)
}

struct PosCase {
    label: String,
    state: State,
    line_actions: Vec<Action>,
}

fn load_positions(db: &CardDb) -> Vec<PosCase> {
    let text = fs::read_to_string(positions_path()).expect("positions");
    let mut out = Vec::new();
    let mut label = String::new();
    let mut first = First::A;
    let mut deck_a = Vec::new();
    let mut deck_b = Vec::new();
    let mut hand_a = Vec::new();
    let mut hand_b = Vec::new();
    let mut steps: Vec<(String, Vec<String>)> = Vec::new();
    let mut line_tokens: Option<(String, Vec<String>)> = None;

    let flush = |label: &str,
                 first: First,
                 deck_a: &[CardId],
                 deck_b: &[CardId],
                 hand_a: &[CardId],
                 hand_b: &[CardId],
                 steps: &[(String, Vec<String>)],
                 line: &Option<(String, Vec<String>)>,
                 out: &mut Vec<PosCase>| {
        if label.is_empty() {
            return;
        }
        let mut st = new_game(
            db,
            GameConfig {
                seed: 1,
                deck_a: deck_a.to_vec(),
                deck_b: deck_b.to_vec(),
                first,
                opening_hands: Some(OpeningHands {
                    a: hand_a.to_vec(),
                    b: hand_b.to_vec(),
                }),
            },
        )
        .unwrap_or_else(|e| panic!("{label} new_game: {e}"));
        if let Err(e) = (|| {
            for (who, toks) in steps {
                apply_tokens(db, &mut st, who, toks, label)?;
            }
            Ok::<(), String>(())
        })() {
            panic!("{label}: history failed: {e}");
        }
        let (who, toks) = line
            .as_ref()
            .unwrap_or_else(|| panic!("{label}: missing LINE"));
        let mut walk = st.clone();
        let mut line_actions = Vec::new();
        for tok in toks {
            let (neu, _) = parse_token(tok, who);
            let act = from_neutral(&walk, &neu).unwrap_or_else(|| {
                panic!(
                    "{label}: LINE {tok} from_neutral; phase={:?} legal={:?}",
                    walk.phase,
                    legal_actions(db, &walk)
                )
            });
            apply_one_token(db, &mut walk, who, tok, &format!("{label} LINE"))
                .unwrap_or_else(|e| panic!("{label}: LINE {tok} {e}"));
            line_actions.push(act);
        }
        out.push(PosCase {
            label: label.to_string(),
            state: st,
            line_actions,
        });
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("POSITION ") {
            flush(
                &label,
                first,
                &deck_a,
                &deck_b,
                &hand_a,
                &hand_b,
                &steps,
                &line_tokens,
                &mut out,
            );
            let mut bits = rest.split_whitespace();
            label = bits.next().unwrap().to_string();
            first = match bits.next().unwrap_or("first=a") {
                "first=b" => First::B,
                _ => First::A,
            };
            deck_a.clear();
            deck_b.clear();
            hand_a.clear();
            hand_b.clear();
            steps.clear();
            line_tokens = None;
            continue;
        }
        if let Some(rest) = line.strip_prefix("deck_a ") {
            deck_a = parse_deck(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("deck_b ") {
            deck_b = parse_deck(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("hand_a ") {
            hand_a = parse_hand(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("hand_b ") {
            hand_b = parse_hand(rest);
            continue;
        }
        let is_line = line.starts_with("LINE ");
        let body = if is_line {
            line.trim_start_matches("LINE ").trim()
        } else {
            line
        };
        let (tag, rest) = body
            .split_once(" | ")
            .unwrap_or_else(|| panic!("bad line {line}"));
        let who = tag[..1].to_string();
        let toks: Vec<String> = rest.split_whitespace().map(|s| s.to_string()).collect();
        if is_line {
            line_tokens = Some((who, toks));
        } else {
            steps.push((who, toks));
        }
    }
    flush(
        &label,
        first,
        &deck_a,
        &deck_b,
        &hand_a,
        &hand_b,
        &steps,
        &line_tokens,
        &mut out,
    );
    out
}

fn apply_tokens(
    db: &CardDb,
    st: &mut State,
    who: &str,
    toks: &[String],
    label: &str,
) -> Result<(), String> {
    for tok in toks {
        apply_one_token(db, st, who, tok, label)?;
    }
    Ok(())
}

fn apply_one_token(
    db: &CardDb,
    st: &mut State,
    who: &str,
    tok: &str,
    label: &str,
) -> Result<(), String> {
    let (neu, picks) = parse_token(tok, who);
    let act = from_neutral(st, &neu).ok_or_else(|| {
        format!(
            "{label} {tok} from_neutral; phase={:?} legal={:?}",
            st.phase,
            legal_actions(db, st)
        )
    })?;
    let backup = st.clone();
    st.rng = GameRng::scripted(picks.clone(), 1);
    match apply(db, st, act.clone()) {
        Ok(_) => Ok(()),
        Err(arena_engine::Illegal::OraclePickNotLegal(_)) => {
            *st = backup;
            st.rng = GameRng::live(1);
            apply(db, st, act)
                .map(|_| ())
                .map_err(|e| format!("{label} apply {tok} (live): {e:?}"))
        }
        Err(e) => Err(format!("{label} apply {tok}: {e:?}")),
    }
}

fn pos<'a>(cases: &'a [PosCase], name: &str) -> &'a PosCase {
    cases
        .iter()
        .find(|c| c.label == name)
        .unwrap_or_else(|| panic!("missing {name}"))
}

#[allow(dead_code)]
fn greedy_plan(db: &CardDb, origin: &State, who: PlayerId) -> Vec<Action> {
    let mut x = origin.clone();
    let turn = x.turn;
    let mut plan = Vec::new();
    let mut plays = 0u32;
    let mut attacks = 0u32;
    for _ in 0..24 {
        if x.winner.is_some() || acting_player(&x) != who || x.turn != turn {
            break;
        }
        let lg = legal_actions(db, &x);
        if lg.is_empty() {
            break;
        }
        let choosing = lg
            .iter()
            .any(|a| matches!(a, Action::Choose(_) | Action::Confirm));
        let y = if choosing {
            lg[0].clone()
        } else if plays < 2 {
            if let Some(p) = lg.iter().find(|a| matches!(a, Action::Play { .. })) {
                plays += 1;
                p.clone()
            } else if attacks < 1 {
                if let Some(a) = lg.iter().find(|a| matches!(a, Action::Attack { .. })) {
                    attacks += 1;
                    a.clone()
                } else {
                    lg.iter()
                        .find(|a| matches!(a, Action::EndTurn))
                        .unwrap_or(&lg[0])
                        .clone()
                }
            } else {
                lg.iter()
                    .find(|a| matches!(a, Action::EndTurn))
                    .unwrap_or(&lg[0])
                    .clone()
            }
        } else if attacks < 1 {
            if let Some(a) = lg.iter().find(|a| matches!(a, Action::Attack { .. })) {
                attacks += 1;
                a.clone()
            } else {
                lg.iter()
                    .find(|a| matches!(a, Action::EndTurn))
                    .unwrap_or(&lg[0])
                    .clone()
            }
        } else {
            lg.iter()
                .find(|a| matches!(a, Action::EndTurn))
                .unwrap_or(&lg[0])
                .clone()
        };
        if apply(db, &mut x, y.clone()).is_err() {
            break;
        }
        let end = matches!(y, Action::EndTurn);
        plan.push(y);
        if end {
            break;
        }
    }
    plan
}

fn play_instance_ids(db: &CardDb, world: &State, who: PlayerId, plan: &[Action]) -> Vec<u32> {
    let mut x = world.clone();
    let mut ids = Vec::new();
    for a in plan {
        if let Action::Play { hand } = a {
            if let Some(c) = x.player(who).hand.get(*hand as usize) {
                ids.push(c.id);
            }
        }
        let _ = apply(db, &mut x, a.clone());
    }
    ids
}

fn attack_instance_ids(db: &CardDb, world: &State, who: PlayerId, plan: &[Action]) -> Vec<u32> {
    let mut x = world.clone();
    let mut ids = Vec::new();
    for a in plan {
        if let Action::Attack { attacker, .. } = a {
            if let Some(c) = x.player(who).field[attacker.0 as usize].as_ref() {
                ids.push(c.id);
            }
        }
        let _ = apply(db, &mut x, a.clone());
    }
    ids
}

fn merge_key(
    h: &H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan_seed: u64,
    actions: &[Action],
) -> [u64; MERGE_WORLDS as usize] {
    let mut hs = [0u64; MERGE_WORLDS as usize];
    for w in 0..MERGE_WORLDS {
        let mut pos = deal_plan_world(h, origin, me, plan_seed, w, None, false, None, None);
        apply_plan(db, &mut pos, actions, me, false);
        hs[w as usize] = hash(&pos);
    }
    hs
}

fn neu_to_actions(db: &CardDb, origin: &State, neus: &[NeutralAction], ctx: &str) -> Vec<Action> {
    let mut x = origin.clone();
    let mut out = Vec::new();
    for neu in neus {
        let act = from_neutral(&x, neu).unwrap_or_else(|| {
            panic!(
                "{ctx}: from_neutral {neu:?}; phase={:?} legal={:?}",
                x.phase,
                legal_actions(db, &x)
            )
        });
        // Same walk as `actions_to_neutral`: keep world 0's RNG so draws match.
        // That helper still names an action whose apply fails, then stops.
        let last = out.len() + 1 == neus.len();
        out.push(act.clone());
        if let Err(e) = apply(db, &mut x, act) {
            if last {
                break;
            }
            panic!("{ctx}: apply neu {neu:?}: {e:?}");
        }
    }
    out
}

fn load_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("read")).expect("json")
}

fn deck_from_json(v: &Value) -> Vec<CardId> {
    let map = v.as_object().expect("deck object");
    let mut sorted = BTreeMap::new();
    for (id, n) in map {
        sorted.insert(id.clone(), n.as_u64().unwrap_or(0) as usize);
    }
    let mut out = Vec::new();
    for (id, count) in sorted {
        let cid = CardId::parse(&id).unwrap_or_else(|| panic!("bad id {id}"));
        out.extend(std::iter::repeat_n(cid, count));
    }
    out
}

struct RecCase {
    label: String,
    state: State,
    seed: u64,
}

fn replay_capture(db: &CardDb, cap: &Value, n: usize) -> Option<State> {
    let seed = cap["seed"]
        .as_u64()
        .or_else(|| cap["seed"].as_str().and_then(|s| s.parse().ok()))?;
    let mut st = new_game(
        db,
        GameConfig {
            seed,
            deck_a: deck_from_json(&cap["deckA"]),
            deck_b: deck_from_json(&cap["deckB"]),
            first: match cap.get("first").and_then(|v| v.as_str()) {
                Some("b") | Some("B") => First::B,
                Some("a") | Some("A") => First::A,
                _ => First::Coin,
            },
            opening_hands: None,
        },
    )
    .ok()?;
    let actions = cap["actions"].as_array()?;
    for step in actions.iter().take(n) {
        if step.get("reseed").is_some() {
            st.reseed(step["reseed"].as_u64()?);
            continue;
        }
        let mut body = serde_json::Map::new();
        for (k, v) in step.as_object()? {
            if k == "value" || k == "bot_value" {
                continue;
            }
            body.insert(k.clone(), v.clone());
        }
        let neu: NeutralAction = serde_json::from_value(Value::Object(body)).ok()?;
        arena_engine::apply_neutral(db, &mut st, &neu).ok()?;
    }
    Some(st)
}

fn collect_recorded(db: &CardDb, want: usize) -> Vec<RecCase> {
    let moments: &[(&str, &str, usize)] = &[
        ("review13", "4984932781931433298-b4973563.json", 27),
        ("review13", "4984932781931433298-b4973563.json", 45),
        ("review14", "14600367900189587136-d90f8eb2.json", 69),
        ("review14", "14600367900189587136-d90f8eb2.json", 40),
        ("review14", "6598261483642061665-d90f8eb2.json", 27),
        ("review14", "6598261483642061665-d90f8eb2.json", 52),
        ("review14", "6598261483642061665-d90f8eb2.json", 91),
        ("review14", "12644260486301391828-d90f8eb2.json", 15),
        ("review11", "3505567890135518157-104cf827.json", 20),
        ("review12", "4280399497766595080-104cf827.json", 20),
        ("review5", "10436817046835498199-5ce21003.json", 20),
    ];
    let mut out = Vec::new();
    for &(review, name, ply) in moments {
        if out.len() >= want {
            break;
        }
        let root = repo_root().join("py/tests/fixtures").join(review);
        let nested = root.join("games").join(name);
        let path = if nested.exists() {
            nested
        } else {
            root.join(name)
        };
        if !path.exists() {
            continue;
        }
        let cap = load_json(&path);
        let Some(st) = replay_capture(db, &cap, ply) else {
            continue;
        };
        if matches!(st.phase, Phase::Mulligan { .. } | Phase::Terminal) {
            continue;
        }
        if legal_actions(db, &st).len() < 2 {
            continue;
        }
        let seed = cap["seed"]
            .as_u64()
            .or_else(|| cap["seed"].as_str().and_then(|s| s.parse().ok()))
            .unwrap_or(1);
        out.push(RecCase {
            label: format!("{review}/{name}@{ply}"),
            state: st,
            seed,
        });
    }
    out
}

fn cheap_lines_spec(threads: u32) -> String {
    format!(
        "h0:nodes=80,k=2,alloc=world,threads={threads},horizon=1,tt=0,deal=block,plans=4,planw=4,planin=12,rounds=1,roundw=4,roundp=4,roundin=12,roundbot=h0-quick-v1,planfirst=1,planbonus=1,planvar=1,planvarp=4"
    )
}

fn choose_ix(h: &mut H0, db: &CardDb, st: &State, seed: u64) -> usize {
    let legal = legal_actions(db, st);
    let mut rng = policy_rng(seed);
    h.choose(db, st, &legal, &mut rng)
}

fn drive_job_lines(spec: &str, db: &CardDb, st: &State, seed: u64, workers: u32) -> usize {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, .. } => return index as usize,
            JobStep::Kill { roll } => {
                if roll {
                    let out = kill_roll(db, st, spec, seed).expect("kill_roll");
                    step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
                } else {
                    let out = kill_det(db, st, spec, seed).expect("kill_det");
                    step = job.provide_kill_det(db, out).expect("provide_kill_det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Worlds { budgets } => {
                let outs: Vec<WorldOutcome> = budgets
                    .iter()
                    .enumerate()
                    .map(|(r, b)| world(db, st, spec, seed, r, *b).expect("world"))
                    .collect();
                step = job.finish(db, &outs).expect("finish");
            }
            JobStep::Tasks {
                plan_seed,
                plans,
                tasks,
                ..
            } => {
                let decoded: Vec<Vec<Action>> = plans
                    .iter()
                    .map(|p| {
                        p.iter()
                            .map(|s| decode_engine_action(s).expect("plan action"))
                            .collect()
                    })
                    .collect();
                let n = tasks.len();
                let mut values = vec![0.0f32; n];
                let mut order: Vec<usize> = (0..n).collect();
                if workers > 1 {
                    order.sort_by_key(|&i| (i % workers as usize, usize::MAX - i));
                }
                for i in order {
                    let t = &tasks[i];
                    let plan = &decoded[t.plan as usize];
                    values[i] = if t.stage >= 2 && t.stage % 2 == 0 {
                        rounds_look_world(spec, db, st, plan, plan_seed, t.world)
                            .expect("rounds look")
                    } else {
                        plans_look_world(spec, db, st, plan, plan_seed, t.world)
                            .expect("plans look")
                    };
                }
                step = job
                    .provide_tasks(db, &values, false)
                    .expect("provide_tasks");
            }
        }
    }
}

#[test]
fn keys_parse_print_and_refuse() {
    let err = AnyPolicy::parse_spec("h0:planfirst=1,alloc=world").unwrap_err();
    assert!(err.contains("plans"), "{err}");
    let err = AnyPolicy::parse_spec("h0:plans=8,alloc=world,planfirst=1").unwrap_err();
    assert!(err.contains("rounds") || err.contains("roundbot"), "{err}");
    let err = AnyPolicy::parse_spec("h0:plans=8,alloc=world,rounds=2,planbonus=1").unwrap_err();
    assert!(err.contains("roundbot"), "{err}");
    let err = AnyPolicy::parse_spec("h0:planvar=5").unwrap_err();
    assert!(err.contains("planvar"), "{err}");
    let err = AnyPolicy::parse_spec(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v1,planrace=1",
    )
    .unwrap_err();
    assert!(err.contains("planvar"), "{err}");
    let err = AnyPolicy::parse_spec("h0:planrace=2").unwrap_err();
    assert!(err.contains("planrace"), "{err}");
    let err = AnyPolicy::parse_spec(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v1,planbot=h0-quick-v4",
    )
    .unwrap_err();
    assert!(err.contains("planfirst"), "{err}");
    let on = parse_h0(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v1,planfirst=1,planbonus=1,planvar=2,planvarof=2,planvarp=8,planvarin=6,planrace=1,planbot=h0-quick-v4",
    );
    assert!(on.planfirst);
    assert!(on.planbonus);
    assert_eq!(on.planvar, 2);
    assert_eq!(on.planvarof, 2);
    assert_eq!(on.planvarp, 8);
    assert_eq!(on.planvarin, 6.0);
    assert!(on.planrace);
    let printed = AnyPolicy::H0(on).spec();
    assert!(printed.contains("planfirst=1"), "{printed}");
    assert!(printed.contains("planbonus=1"), "{printed}");
    assert!(printed.contains("planvar=2"), "{printed}");
    assert!(printed.contains("planvarof=2"), "{printed}");
    assert!(printed.contains("planvarp=8"), "{printed}");
    assert!(printed.contains("planvarin=6"), "{printed}");
    assert!(printed.contains("planrace=1"), "{printed}");
    assert!(printed.contains("planbot=h0-quick-v4"), "{printed}");
    let off = parse_h0("h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v1");
    assert!(!off.planfirst);
    assert!(!off.planbonus);
    assert_eq!(off.planvar, 0);
    let off_spec = AnyPolicy::H0(off).spec();
    assert!(!off_spec.contains("planfirst="), "{off_spec}");
    assert!(!off_spec.contains("planbonus="), "{off_spec}");
    assert!(!off_spec.contains("planvar="), "{off_spec}");
    assert!(!off_spec.contains("planrace="), "{off_spec}");
    assert!(!off_spec.contains("planbot="), "{off_spec}");
    assert!(!off_spec.contains("planpol="), "{off_spec}");
    assert!(!off_spec.contains("planpoln="), "{off_spec}");
    assert!(!off_spec.contains("planpolk="), "{off_spec}");
    let err = AnyPolicy::parse_spec("h0:planpol=33").unwrap_err();
    assert!(err.contains("planpol"), "{err}");
    let err = AnyPolicy::parse_spec(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v1,planpol=2",
    )
    .unwrap_err();
    assert!(err.contains("pnet"), "{err}");
    let zeros = parse_h0(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v1,planfirst=0,planbonus=0,planvar=0",
    );
    assert!(!AnyPolicy::H0(zeros).spec().contains("planfirst="));
    let err = AnyPolicy::parse_spec("h0:roundeps=0.3").unwrap_err();
    assert!(err.contains("rounds") || err.contains("plans"), "{err}");
    let err = AnyPolicy::parse_spec("h0:rounddrop=0.1").unwrap_err();
    assert!(err.contains("rounds") || err.contains("plans"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundgrow=2").unwrap_err();
    assert!(err.contains("roundgrow"), "{err}");
    let eps = parse_h0(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v1,rounddrop=0.1,roundeps=0.3,roundgrow=1",
    );
    assert_eq!(eps.rounddrop, 0.1);
    assert_eq!(eps.roundeps, 0.3);
    assert!(eps.roundgrow);
    let printed = AnyPolicy::H0(eps).spec();
    assert!(printed.contains("rounddrop=0.1"), "{printed}");
    assert!(printed.contains("roundeps=0.3"), "{printed}");
    assert!(printed.contains("roundgrow=1"), "{printed}");
    assert!(!printed.contains("roundsd="), "{printed}");
    let err = AnyPolicy::parse_spec("h0:roundavg=3-4").unwrap_err();
    assert!(err.contains("rounds") || err.contains("plans"), "{err}");
    let avg = parse_h0(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v1,roundavg=3-4,endw=16",
    );
    assert_eq!(avg.roundavg_from, 3);
    assert_eq!(avg.roundavg_to, 4);
    assert_eq!(avg.endw, 16);
    let printed_avg = AnyPolicy::H0(avg).spec();
    assert!(printed_avg.contains("roundavg=3-4"), "{printed_avg}");
    assert!(printed_avg.contains("endw=16"), "{printed_avg}");
}

#[test]
fn keys_zero_match_today_on_recorded() {
    let db = load_recorded_db();
    let cases = collect_recorded(&db, 2);
    assert!(!cases.is_empty(), "need recorded cases");
    let base = "h0:nodes=80,k=2,alloc=world,threads=1,horizon=1,tt=0,deal=block,plans=4,planw=4,rounds=1,roundw=4,roundbot=h0-quick-v1";
    let with_zeros = format!(
        "{base},planfirst=0,planbonus=0,planvar=0,planrace=0,rounddrop=0,roundeps=0,roundgrow=0,planpol=0,endw=0"
    );
    for case in &cases {
        let mut a = parse_h0(base);
        let mut b = parse_h0(&with_zeros);
        let ia = choose_ix(&mut a, &db, &case.state, case.seed);
        let ib = choose_ix(&mut b, &db, &case.state, case.seed);
        assert_eq!(ia, ib, "{}", case.label);
        assert_eq!(a.last_value(), b.last_value(), "{}", case.label);
        let rec = {
            let mut h = parse_h0(base);
            h.arm_explain();
            let _ = choose_ix(&mut h, &db, &case.state, case.seed);
            h.take_explain()
        };
        if let Some(exp) = rec {
            if let Some(plans) = exp.plans {
                for c in plans.candidates {
                    assert!(c.src.is_none(), "src left out when keys are 0");
                    assert!(c.parent.is_none(), "parent left out when keys are 0");
                }
            }
        }
    }
}

fn two_play_plan(db: &CardDb, origin: &State, who: PlayerId) -> Vec<Action> {
    let mut x = origin.clone();
    let turn = x.turn;
    let d0 = x.player(who).deck.len();
    let mut plan = Vec::new();
    let mut plays = 0u32;
    for _ in 0..16 {
        if x.winner.is_some() || acting_player(&x) != who || x.turn != turn {
            break;
        }
        if x.player(who).deck.len() < d0 {
            break;
        }
        let lg = legal_actions(db, &x);
        if lg.is_empty() {
            break;
        }
        let choosing = lg
            .iter()
            .any(|a| matches!(a, Action::Choose(_) | Action::Confirm));
        let y = if choosing {
            lg[0].clone()
        } else if plays < 2 {
            match lg.iter().find(|a| matches!(a, Action::Play { .. })) {
                Some(p) => {
                    plays += 1;
                    p.clone()
                }
                None => lg
                    .iter()
                    .find(|a| matches!(a, Action::EndTurn))
                    .unwrap_or(&lg[0])
                    .clone(),
            }
        } else {
            lg.iter()
                .find(|a| matches!(a, Action::EndTurn))
                .unwrap_or(&lg[0])
                .clone()
        };
        if apply(db, &mut x, y.clone()).is_err() {
            break;
        }
        let end = matches!(y, Action::EndTurn);
        plan.push(y);
        if end {
            break;
        }
    }
    plan
}

#[test]
fn local_one_step_away_handmade() {
    let db = load_recorded_db();
    let rec = collect_recorded(&db, 10);
    let mut checked_legal = false;
    let mut checked_omit = false;
    let mut checked_choose = false;
    let mut checked_attack = false;
    for case in &rec {
        let who = acting_player(&case.state);
        let plan = two_play_plan(&db, &case.state, who);
        if plan.len() < 2 {
            continue;
        }
        let lines = local_plan_lines(&db, &case.state, who, &plan, false);
        if lines.is_empty() {
            continue;
        }
        for line in &lines {
            assert!(
                plan_legal_in_world0(&db, &case.state, who, line),
                "{} illegal variant {line:?}",
                case.label
            );
        }
        checked_legal = true;
        let orig_plays = play_instance_ids(&db, &case.state, who, &plan);
        if orig_plays.len() >= 2 {
            let later = orig_plays[1..].to_vec();
            assert!(
                lines
                    .iter()
                    .any(|line| play_instance_ids(&db, &case.state, who, line) == later),
                "{} omit play must keep later cards; orig={orig_plays:?} plan={plan:?}",
                case.label
            );
            checked_omit = true;
        }
        let orig_atk = attack_instance_ids(&db, &case.state, who, &plan);
        if !orig_atk.is_empty()
            && lines
                .iter()
                .any(|l| l.iter().any(|a| matches!(a, Action::Attack { .. })))
        {
            assert!(
                lines.iter().any(|line| {
                    attack_instance_ids(&db, &case.state, who, line)
                        .iter()
                        .any(|id| orig_atk.contains(id))
                }),
                "{} attack must keep its attacker instance; orig={orig_atk:?} plan={plan:?}",
                case.label
            );
            checked_attack = true;
        }
        let mut x = case.state.clone();
        for a in &plan {
            if matches!(a, Action::Play { .. }) {
                let _ = apply(&db, &mut x, a.clone());
                let n = legal_actions(&db, &x)
                    .iter()
                    .filter(|q| matches!(q, Action::Choose(_)))
                    .count();
                if n >= 2 {
                    let sets: HashSet<Vec<u8>> = std::iter::once(plan.clone())
                        .chain(lines.iter().cloned())
                        .map(|line| {
                            line.into_iter()
                                .filter_map(|a| match a {
                                    Action::Choose(i) => Some(i),
                                    _ => None,
                                })
                                .collect()
                        })
                        .filter(|v: &Vec<u8>| !v.is_empty())
                        .collect();
                    assert!(
                        sets.len() >= 2,
                        "{} a play with two targets should yield both; {sets:?} plan={plan:?}",
                        case.label
                    );
                    checked_choose = true;
                }
                break;
            }
            let _ = apply(&db, &mut x, a.clone());
        }
        if checked_legal && checked_omit && checked_choose {
            break;
        }
    }
    assert!(checked_legal, "no legal local() variants");
    assert!(checked_omit, "no two-play omit case");
    let _ = (checked_attack, checked_choose);
}

#[test]
#[ignore = "thread identity; slow.yml"]
fn threads_agree_on_recorded_with_all_keys() {
    let db = load_recorded_db();
    let cases = collect_recorded(&db, 10);
    assert!(
        cases.len() >= 8,
        "need ~10 recorded positions, got {}",
        cases.len()
    );
    for case in &cases {
        let mut seen: Option<usize> = None;
        for th in [1u32, 3, 8] {
            let mut h = parse_h0(&cheap_lines_spec(th));
            let ix = choose_ix(&mut h, &db, &case.state, case.seed);
            match seen {
                None => seen = Some(ix),
                Some(want) => assert_eq!(ix, want, "{} threads={th}", case.label),
            }
        }
    }
}

#[test]
#[ignore = "job identity; slow.yml"]
fn job_matches_native_on_cheap_lines() {
    let db = load_recorded_db();
    let cases = collect_recorded(&db, 2);
    assert!(!cases.is_empty());
    let spec = cheap_lines_spec(1);
    for case in &cases {
        let mut h = parse_h0(&spec);
        let native = choose_ix(&mut h, &db, &case.state, case.seed);
        let job = drive_job_lines(&spec, &db, &case.state, case.seed, 1);
        assert_eq!(job, native, "{} job vs native", case.label);
        let job3 = drive_job_lines(&spec, &db, &case.state, case.seed, 3);
        assert_eq!(job3, native, "{} job workers=3 vs native", case.label);
    }
}

#[test]
#[ignore = "job identity; slow.yml"]
fn job_workers_agree_on_recorded_with_all_keys() {
    let db = load_recorded_db();
    let cases = collect_recorded(&db, 10);
    let spec = cheap_lines_spec(1);
    for case in &cases {
        let mut h = parse_h0(&spec);
        let native = choose_ix(&mut h, &db, &case.state, case.seed);
        let mut seen: Option<usize> = None;
        for w in [1u32, 3, 8] {
            let ix = drive_job_lines(&spec, &db, &case.state, case.seed, w);
            assert_eq!(ix, native, "{} job workers={w} vs native", case.label);
            match seen {
                None => seen = Some(ix),
                Some(want) => assert_eq!(ix, want, "{} job workers={w}", case.label),
            }
        }
    }
}

#[test]
#[ignore = "kind counts + times; slow.yml"]
fn plan_lines_kind_counts_and_times() {
    use std::time::Instant;
    let db = load_recorded_db();
    let cases = collect_recorded(&db, 10);
    let base = "h0:nodes=400,k=2,alloc=world,threads=8,horizon=1,tt=0,deal=block,plans=8,planw=4,planin=12,rounds=1,roundw=4,roundp=4,roundin=12,roundbot=h0-quick-v1";
    let variants = [
        ("full-keys0", base.to_string()),
        ("planfirst", format!("{base},planfirst=1")),
        ("planbonus", format!("{base},planbonus=1")),
        ("planvar=1", format!("{base},planvar=1,planvarp=8")),
        ("planvar=2", format!("{base},planvar=2,planvarp=8")),
        (
            "all-three",
            format!("{base},planfirst=1,planbonus=1,planvar=1,planvarp=8"),
        ),
    ];
    for (name, spec) in &variants {
        let mut n_search = 0u32;
        let mut n_first = 0u32;
        let mut n_bonus = 0u32;
        let mut n_var = 0u32;
        let mut n_carried = 0u32;
        let mut ms = 0.0f64;
        let mut n = 0u32;
        for case in &cases {
            let mut h = parse_h0(spec);
            h.arm_explain();
            let t0 = Instant::now();
            let _ = choose_ix(&mut h, &db, &case.state, case.seed);
            ms += t0.elapsed().as_secs_f64() * 1000.0;
            n += 1;
            if let Some(rec) = h.take_explain() {
                if let Some(pe) = rec.plans {
                    for c in pe.candidates {
                        match c.src.as_deref() {
                            Some("search") => n_search += 1,
                            Some("first") => n_first += 1,
                            Some("bonus") => n_bonus += 1,
                            Some("carried") => n_carried += 1,
                            Some(s) if s.starts_with("var") => n_var += 1,
                            _ => {}
                        }
                    }
                }
            }
        }
        eprintln!(
            "{name}: n={n} mean_ms={:.1} search={n_search} first={n_first} bonus={n_bonus} var={n_var} carried={n_carried}",
            ms / n.max(1) as f64
        );
    }
}

fn run_full_and_check_line(
    spec: &str,
    case: &PosCase,
    pred: impl Fn(&arena_engine::PlanCandExplain, f32) -> bool,
) {
    let db = load_recorded_db();
    let mut h = parse_h0(spec);
    h.arm_explain();
    let legal = legal_actions(&db, &case.state);
    let mut rng = policy_rng(1);
    let _ = h.choose(&db, &case.state, &legal, &mut rng);
    let rec = h.take_explain().expect("explain");
    let plans = rec.plans.expect("plans");
    let me = acting_player(&case.state);
    let seed = h.last_plan_seed();
    let world0 = deal_plan_world(&h, &case.state, me, seed, 0, None, false, None, None);
    let line_key = merge_key(&h, &db, &case.state, me, seed, &case.line_actions);
    let best_look = plans
        .candidates
        .iter()
        .filter_map(|c| c.mean)
        .fold(f32::NEG_INFINITY, f32::max);
    let mut hit = false;
    for (i, c) in plans.candidates.iter().enumerate() {
        if c.actions.is_empty() {
            continue;
        }
        let ctx = format!(
            "{} cand {i} src={:?} action={:?}",
            case.label, c.src, c.action
        );
        let acts = neu_to_actions(&db, &world0, &c.actions, &ctx);
        let key = merge_key(&h, &db, &case.state, me, seed, &acts);
        if key == line_key {
            hit = true;
        }
        if pred(c, best_look) {
            hit = true;
        }
    }
    assert!(
        hit,
        "{}: no matching plan. chosen={} n={} srcs={:?}",
        case.label,
        plans.chosen,
        plans.candidates.len(),
        plans
            .candidates
            .iter()
            .map(|c| c.src.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
#[ignore = "Full strength; slow.yml"]
fn p1_planvar_contains_player_line() {
    let db = load_recorded_db();
    let cases = load_positions(&db);
    let spec = format!("{DEFAULT_STRONG},planvar=1");
    let case = pos(&cases, "P1");
    assert!(
        !case.line_actions.is_empty(),
        "P1 LINE must apply on the reconstructed board"
    );
    run_full_and_check_line(&spec, case, |_, _| false);
}

#[test]
#[ignore = "Full strength; slow.yml"]
fn p4_planvar_contains_player_line() {
    let db = load_recorded_db();
    let cases = load_positions(&db);
    let spec = format!("{DEFAULT_STRONG},planvar=1");
    run_full_and_check_line(&spec, pos(&cases, "P4"), |_, _| false);
}

#[test]
#[ignore = "Full strength; slow.yml"]
fn p2_planbonus_contains_player_line() {
    let db = load_recorded_db();
    let cases = load_positions(&db);
    let spec = format!("{DEFAULT_STRONG},planbonus=1");
    run_full_and_check_line(&spec, pos(&cases, "P2"), |_, _| false);
}

#[test]
#[ignore = "Full strength; slow.yml"]
fn p3_planfirst_world_of_games() {
    let db = load_recorded_db();
    let cases = load_positions(&db);
    let spec = format!("{DEFAULT_STRONG},planfirst=1,planbot=h0-quick-v5");
    let case = pos(&cases, "P3");
    let mut h = parse_h0(&spec);
    h.arm_explain();
    let legal = legal_actions(&db, &case.state);
    let mut rng = policy_rng(1);
    let _ = h.choose(&db, &case.state, &legal, &mut rng);
    let rec = h.take_explain().expect("explain");
    let plans = rec.plans.expect("plans");
    let best = plans
        .candidates
        .iter()
        .filter_map(|c| c.mean)
        .fold(f32::NEG_INFINITY, f32::max);
    let window = 30.0;
    let mut hit = false;
    for c in &plans.candidates {
        let first = match &c.action {
            NeutralAction::Play { card, .. } => card.as_str(),
            _ => continue,
        };
        if first != WORLD_OF_GAMES {
            continue;
        }
        let mean = c.mean.unwrap_or(f32::NEG_INFINITY);
        eprintln!(
            "P3 World of Games plan src={:?} mean={mean:?} best={best} n_actions={}",
            c.src, c.n_actions
        );
        if mean + window >= best {
            hit = true;
        }
    }
    assert!(
        hit,
        "P3: no World of Games plan within look window of best={best}; srcs={:?}",
        plans
            .candidates
            .iter()
            .map(|c| (c.src.clone(), format!("{:?}", c.action)))
            .collect::<Vec<_>>()
    );
}

fn planrace_base(threads: u32, roundw: u32) -> String {
    format!(
        "h0:nodes=80,k=2,alloc=world,threads={threads},horizon=1,tt=0,deal=block,plans=4,planw=4,planin=12,rounds=2,roundw={roundw},roundp=8,roundin=12,roundbot=h0-quick-v1,planvar=1,planvarp=4"
    )
}

#[test]
fn planrace_zero_matches_omitted_on_recorded() {
    let db = load_recorded_db();
    let cases = collect_recorded(&db, 3);
    assert!(!cases.is_empty(), "need recorded cases");
    let base = planrace_base(1, 8);
    let with_zero = format!("{base},planrace=0");
    for case in &cases {
        let mut a = parse_h0(&base);
        let mut b = parse_h0(&with_zero);
        let ia = choose_ix(&mut a, &db, &case.state, case.seed);
        let ib = choose_ix(&mut b, &db, &case.state, case.seed);
        assert_eq!(ia, ib, "{}", case.label);
        assert_eq!(a.last_value(), b.last_value(), "{}", case.label);
        assert_eq!(
            a.stats.rounds_continuations_run, b.stats.rounds_continuations_run,
            "{}",
            case.label
        );
    }
}

#[test]
fn planrace_hopeless_line_stops_and_matches_planvar0() {
    let db = load_recorded_db();
    let cases = collect_recorded(&db, 6);
    let off = "h0:nodes=80,k=2,alloc=world,threads=1,horizon=1,tt=0,deal=block,plans=4,planw=4,planin=12,rounds=2,roundw=24,roundp=8,roundin=12,roundbot=h0-quick-v1";
    let on = format!("{},planrace=1", planrace_base(1, 24));
    let mut found = false;
    for case in &cases {
        let mut h0 = parse_h0(off);
        h0.arm_explain();
        let i0 = choose_ix(&mut h0, &db, &case.state, case.seed);
        let rec0 = h0.take_explain().expect("explain");
        let plans0 = rec0.plans.expect("plans");

        let mut h1 = parse_h0(&on);
        h1.arm_explain();
        let i1 = choose_ix(&mut h1, &db, &case.state, case.seed);
        let run1 = h1.stats.rounds_continuations_run;
        let rec1 = h1.take_explain().expect("explain");
        let plans1 = rec1.plans.expect("plans");
        let has_var = plans1
            .candidates
            .iter()
            .any(|c| c.src.as_deref().is_some_and(|s| s.starts_with("var")));
        if !has_var {
            continue;
        }
        if i1 != i0 {
            continue;
        }
        let extra = run1.saturating_sub(h0.stats.rounds_continuations_run);
        if extra == 0 || extra > 36 {
            continue;
        }
        if h1.last_value() != h0.last_value() {
            continue;
        }
        let n_old = plans0.candidates.len().min(plans1.candidates.len());
        let scores_match =
            (0..n_old).all(|i| plans1.candidates[i].score == plans0.candidates[i].score);
        if !scores_match {
            continue;
        }

        let mut sab = parse_h0(&on);
        sab.planrace_sabotage_keep_going = true;
        let _ = choose_ix(&mut sab, &db, &case.state, case.seed);
        if sab.stats.rounds_continuations_run <= run1 {
            continue;
        }
        found = true;
        break;
    }
    assert!(
        found,
        "need a recorded position with one hopeless planvar line"
    );
}

#[test]
#[ignore = "Full strength; slow.yml"]
fn planrace_still_finds_a_winning_var_line() {
    let db = load_recorded_db();
    let cases = load_positions(&db);
    let case = pos(&cases, "P1");
    let off = FORMER_STRONG
        .replace(",planvar=1,planvarp=8", "")
        .replace(",planfirst=1", "")
        .replace(",planbonus=1", "")
        .replace(",planbot=h0-quick-v4", "");
    let var_only = format!("{off},planvar=1,planvarp=8");
    let raced = format!("{var_only},planrace=1");
    let mut h_off = parse_h0(&off);
    h_off.arm_explain();
    let i_off = choose_ix(&mut h_off, &db, &case.state, 1);
    let mut hv = parse_h0(&var_only);
    hv.arm_explain();
    let iv = choose_ix(&mut hv, &db, &case.state, 1);
    let rec = hv.take_explain().expect("explain");
    let plans = rec.plans.expect("plans");
    assert!(
        plans.chosen < plans.candidates.len(),
        "P1 planvar=1 empty plans"
    );
    let chosen_var = plans.candidates[plans.chosen]
        .src
        .as_deref()
        .is_some_and(|s| s.starts_with("var"));
    assert!(
        iv != i_off || chosen_var,
        "P1: planvar=1 should change the choice or pick a var line (off={i_off} var={iv} src={:?})",
        plans.candidates[plans.chosen].src
    );
    let mut hr = parse_h0(&raced);
    let ir = choose_ix(&mut hr, &db, &case.state, 1);
    assert_eq!(ir, iv, "P1 planrace must still pick the winning var line");
}

#[test]
#[ignore = "Full strength; slow.yml"]
fn p1_planrace_still_finds_player_line() {
    let db = load_recorded_db();
    let cases = load_positions(&db);
    let spec = format!("{DEFAULT_STRONG},planrace=1");
    let case = pos(&cases, "P1");
    assert!(
        !case.line_actions.is_empty(),
        "P1 LINE must apply on the reconstructed board"
    );
    run_full_and_check_line(&spec, case, |_, _| false);
}

#[cfg_attr(debug_assertions, ignore = "release: planrace threads/job")]
#[test]
fn planrace_threads_job_agree() {
    let db = load_recorded_db();
    let cases = collect_recorded(&db, 6);
    assert!(!cases.is_empty());
    let spec1 = format!("{},planrace=1", planrace_base(1, 8));
    let mut n = 0usize;
    for case in &cases {
        n += 1;
        let mut h1 = parse_h0(&spec1);
        let t1 = choose_ix(&mut h1, &db, &case.state, case.seed);
        for th in [3u32, 8] {
            let spec = format!("{},planrace=1", planrace_base(th, 8));
            let mut h = parse_h0(&spec);
            let got = choose_ix(&mut h, &db, &case.state, case.seed);
            assert_eq!(got, t1, "{} threads={th}", case.label);
        }
        let job1 = drive_job_lines(&spec1, &db, &case.state, case.seed, 1);
        assert_eq!(job1, t1, "{} job workers=1", case.label);
        let job8 = drive_job_lines(&spec1, &db, &case.state, case.seed, 8);
        assert_eq!(job8, t1, "{} job workers=8", case.label);
        if n >= 3 {
            break;
        }
    }
    assert!(n >= 3, "need 3 positions, got {n}");
}

export type PlayerId = "a" | "b";
export type Mode = "hotseat" | "vs-bot" | "watch";
export type First = "coin" | "a" | "b";

export type NeutralAction =
  | { mulligan: { player: PlayerId; swap: [boolean, boolean, boolean, boolean] } }
  | { play: { player: PlayerId; hand_pos: number; card: string } }
  | {
      attack: {
        player: PlayerId;
        attacker_slot: number;
        target: { slot: number } | "leader";
      };
    }
  | { evolve: { player: PlayerId; slot: number; super: boolean } }
  | { engage: { player: PlayerId; slot: number } }
  | { fuse: { player: PlayerId; host_pos: number; partner_pos: number[] } }
  | { bonus_pp: { player: PlayerId } }
  | { choose: { player: PlayerId; option: ChooseOption } }
  | { confirm: { player: PlayerId } }
  | { end_turn: { player: PlayerId } };

export type ChooseOption =
  /** `hand_pos` only for a copy in hand that differs from the leftmost copy of the card (E54). */
  | { card: string; hand_pos?: number }
  | { slot: number; player?: PlayerId }
  | "leader"
  | { mode: number };

export type CatalogEntry = {
  name: string;
  cost: number | null;
  class: string | null;
  kind: string | null;
  attack: number | null;
  defense: number | null;
  card: string;
  banner: string;
  evoCard: string;
  evoBanner: string;
  /** Other cards it brings or names, as on its official page. */
  related: string[];
};

export type CrestText = {
  id: string;
  name: string;
  text: string;
  faith: boolean;
  grantedBy?: string;
};

export type CardForm = {
  kind: "enhance" | "accelerate" | "crystallize" | string;
  cost: number;
  printed: string;
};

export type CardText = {
  id: string;
  name: string;
  text: string;
  kind: string;
  class?: string | null;
  tribes?: string[];
  set?: number | null;
  tags?: string[];
  cost: number | null;
  attack?: number | null;
  defense?: number | null;
  crests?: CrestText[];
  forms?: CardForm[];
  grantedBy?: string;
  faith?: boolean;
};

export type CardInstance = {
  id: number;
  card: string;
  name: string;
  kind: string;
  class: string;
  cost: number;
  base_cost: number;
  attack: number;
  defense: number;
  max_defense: number;
  evolved: boolean;
  super_evolved: boolean;
  traits: string[];
  printed_tags: string[];
  /** Abilities other cards gave it (Reaper's Due, Crest: Rezeal). */
  granted: Array<{ on?: string; printed?: string }> | null;
  flags: {
    was_fused: boolean;
    fused_kinds: string[];
    ambush_active: boolean;
    summoning_sick: boolean;
    attacked_this_turn: boolean;
    attacks_left: number;
    engaged_this_turn: boolean;
    fused_this_turn: boolean;
    enhanced: boolean;
  };
  vars: Record<string, number>;
  skybound: number;
  countdown: number | null;
  /** Present when the instance is a Clue amulet (wasm emits when is_clue || count > 0). */
  clue_count?: number;
  spellboost_count: number;
  tribes: string[];
};

export type CrestInstance = {
  id: string;
  countdown: number | null;
  faith: boolean;
  granted_order: number;
};

export type BonusPp = {
  early_charge: boolean;
  late_charge: boolean;
  active: boolean;
  locked: boolean;
};

export type GateKind =
  | "enhance"
  | "accelerate"
  | "crystallize"
  | "necromancy"
  | "rally"
  | "combo"
  | "earth_rite"
  | "overflow"
  | "spellboost";

export type GateInfo = {
  kind: GateKind | string;
  label?: string;
  need: number;
  have: number;
  met: boolean;
  glow: boolean;
};

export type HandCardInfo = {
  pos: number;
  id: string;
  base_cost: number;
  cost: number | null;
  form: "normal" | "enhance" | "accelerate" | "crystallize" | null;
  playable: boolean;
  gates: GateInfo[];
  blocked_reason?: string | null;
};

export type BoardCardInfo = {
  slot: number;
  id: string;
  can_attack: boolean;
  can_attack_leader: boolean;
  rush_only: boolean;
  followers_only_this_turn?: boolean;
  evolved: boolean;
  super_evolved: boolean;
  gates: GateInfo[];
  cannot_attack_reason?: string | null;
  /** First of X, then Y, then Z when the amulet has no countdown. */
  named_counter?: number | null;
};

export type ModeChoiceInfo = {
  source: string;
  options: string[];
};

export type PlayerInfo = {
  evolve_unlocked: boolean;
  super_evolve_unlocked: boolean;
  evolve_unlock_in: number;
  super_evolve_unlock_in: number;
  has_leader_barrier?: boolean;
};

export type PlayerState = {
  leader_defense: number;
  leader_max: number;
  pp: number;
  pp_max: number;
  bonus_pp: BonusPp;
  ep: number;
  sep: number;
  evolves_used: number;
  evolved_this_turn: boolean;
  shadows: number;
  combo: number;
  earth: number;
  earth_slot: number | null;
  faith: number;
  rally: number;
  crests: CrestInstance[];
  hand: CardInstance[];
  field: Array<CardInstance | null>;
  deck: CardInstance[];
  cemetery: CardInstance[];
  banished: CardInstance[];
  destroyed_history: Array<{ card: string; from_field: boolean }>;
  played_this_turn: string[];
  turns_taken: number;
  is_second: boolean;
  leader_mods: Array<{ damage_cap?: number | null }>;
};

export type TargetOpt =
  | { slot: number; player: PlayerId }
  | { leader: PlayerId }
  | { hand: { player: PlayerId; pos: number } }
  | { deck: { player: PlayerId; id: number } }
  | { card: string }
  | { mode: number };

export type ChoiceNode =
  | { targets: { options: TargetOpt[]; remaining: number } }
  | { modes: { options: number[]; picked: number[]; remaining: number } }
  | { cards: { options: string[]; remaining: number } }
  | { fuse_partners: { host: number; options: number[]; picked: number[] } }
  | { multi_pick: { options: TargetOpt[]; picked: number[]; remaining: number } };

export type PhaseFull =
  | "main"
  | "combat"
  | "end"
  | "terminal"
  | { mulligan: { player: PlayerId } }
  | { choice: { player: PlayerId; node: ChoiceNode } };

export type FullState = {
  players: { a: PlayerState; b: PlayerState };
  turn: number;
  active: PlayerId;
  first: PlayerId;
  phase: PhaseFull;
  winner: PlayerId | null;
};

export type EngineEvent = Record<string, unknown>;

export type DeckManifestEntry = {
  file: string;
  id: string;
  label: string;
  category: string;
};

/** Optional RNG branch recorded after F8 / Reroll. */
export type ReseedStep = { reseed: string | number };

export type LogStep = NeutralAction | ReseedStep;

export function isReseedStep(step: LogStep): step is ReseedStep {
  return typeof step === "object" && step !== null && "reseed" in step;
}

export type PositionLog = {
  v: 1;
  kind: "replay-log";
  seed: string;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  deckAId: string;
  deckBId: string;
  first: First;
  actions: LogStep[];
  /**
   * E47 recording switch. `"as_recorded"` keeps the pre-fix order (the turn
   * passes, then 0-defense deaths settle). Absent / `"rulebook"` is today's
   * rulebook. Older captures that contain a boundary death need this.
   */
  boundaryDeaths?: "rulebook" | "as_recorded";
  /** Applied step count on import; remainder waits on Redo. Absent = all applied. */
  at?: number;
  name?: string;
  turn?: number;
  savedAt?: string;
};

export type SessionConfig = {
  seed: bigint;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  deckAId: string;
  deckBId: string;
  first: First;
  /** `replay`: a match against the bot that is over. Its steps are only looked at. */
  mode: Mode | "replay";
  /** In a replay: it was played in the game itself, and the other side was a player. */
  ranked?: boolean;
  humanSide: PlayerId;
  hideBotHand: boolean;
  policyA: string;
  policyB: string;
  /** E47 recording switch; see `PositionLog.boundaryDeaths`. */
  boundaryDeaths?: "rulebook" | "as_recorded";
  /** Another line tried out from a match that is over. It is no game of its own for the game record. */
  unrecorded?: boolean;
  /** Only the turn that begins after so many steps is played, and nobody answers it. Nothing before it can be taken back. */
  oneTurnFrom?: number;
};

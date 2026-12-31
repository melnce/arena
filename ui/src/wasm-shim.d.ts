declare module "../pkg/arena_wasm.js" {
  export default function init(module?: unknown): Promise<unknown>;
  export class Game {
    constructor(
      seed: number | bigint | string,
      deckA: string,
      deckB: string,
      first: string,
    );
    legal(): string;
    apply(action: string): string;
    applyEngineAction(action: string): string;
    engineActionToNeutral(action: string): string;
    snapshot(): string;
    full(): string;
    hash(): string;
    phase(): string;
    clone(): Game;
    free(): void;
    acting(): string;
    active(): string;
    turn(): number;
    winner(): string | null;
    botAction(policy: string, seed: number | bigint | string): string;
    botActionValue(policy: string, seed: number | bigint | string): string;
    h0JobStart(
      policy: string,
      seed: number | bigint | string,
      which?: string,
      skip?: number,
      carriedPlan?: string,
    ): string;
    h0KillDet(
      policy: string,
      seed: number | bigint | string,
      which?: string,
      skip?: number,
    ): string;
    h0KillRoll(
      policy: string,
      seed: number | bigint | string,
      which?: string,
      skip?: number,
    ): string;
    h0JobKillDet(outcomeJson: string, which?: string): string;
    h0JobKillRoll(outcomeJson: string, which?: string): string;
    h0JobWorld(
      policy: string,
      seed: number | bigint | string,
      r: number,
      budget: number,
      which?: string,
      skip?: number,
    ): string;
    h0JobFinish(outcomesJson: string, which?: string): string;
    h0JobProvideTasks(valuesJson: string, abort?: boolean, which?: string): string;
    plansLookWorld(
      policy: string,
      planJson: string,
      planSeed: number | bigint | string,
      world: number,
      which?: string,
    ): number;
    roundsLookWorld(
      policy: string,
      planJson: string,
      planSeed: number | bigint | string,
      world: number,
      which?: string,
    ): number;
    enterPlan(spec: string, planSeed: number | bigint | string, planSlot?: number): void;
    clearPlan(planSlot?: number): void;
    applyPlanEngineAction(action: string, planSlot?: number): void;
    viewKey(which?: string): string;
    ownTurnBotDecision(): boolean;
    botTurnStillActive(player: string): boolean;
    followIndex(viewKey: number | bigint | string, action: string): number | null;
    engineActionAt(which: string | undefined, index: number): string;
    planRolloutContinues(actions: number, planSlot?: number): boolean;
    planJudge(spec: string, planSeed: number | bigint | string, planSlot?: number): number;
    planJudgeTerminal(spec: string, planSlot?: number): number | null;
    planJudgeWorld(
      spec: string,
      planSeed: number | bigint | string,
      world: number,
      planSlot?: number,
    ): number;
    copyPlanFromLive(planSlot?: number): void;
    planHash(planSlot?: number): string;
    planBotTurnStillActive(player: string, planSlot?: number): boolean;
    endptsPhase(player?: string): number;
    handInfo(player: string): string;
    boardInfo(player: string): string;
    playerInfo(player: string): string;
    modeChoiceInfo(): string;
    reseed(seed: number | bigint | string): void;
    debugGrantCantAttackLeader(player: string, slot: number): void;
  }
  export class BestofHost {
    static fromSpec(spec: string): BestofHost;
    reset(): void;
    bestof(): number;
    bestofre(): number;
    hasPlan(): boolean;
    counters(): string;
    beginDecision(game: Game, seed: number | bigint | string): string;
    resume(game: Game): string;
    install(candsJson: string): void;
    closePlanning(): void;
    free(): void;
  }
  export class PlansHost {
    static fromSpec(spec: string): PlansHost;
    reset(): void;
    plans(): number;
    hasPlan(): boolean;
    beginDecision(game: Game): string;
    install(restJson: string, judged?: number): void;
    free(): void;
  }
  export function cardText(id: string): string;
  export function bundleInfo(): string;
  export function version(): string;
  export function botPolicies(): string;
  export function mixSeed(a: number | bigint | string, b: number | bigint | string): string;
  export function planSeedFromDecisionSeed(seed: number | bigint | string): string;
  export function rolloutDecisionSeed(
    planSeed: number | bigint | string,
    planIndex: number,
    actionIndex: number,
  ): string;
  export function rolloutSpec(spec: string): string;
  export function stripBestofKeys(spec: string): string;
  export function specBestof(spec: string): number;
  export function specPlans(spec: string): number;
  export function h0PrintedSpec(spec: string): string;
  export function planJudgeReduce(values: number[] | Float32Array): number;
}

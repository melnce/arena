/** Wall-time guard for the Max bot level (switches to Full strength mid-turn). */

import { stripPlanFollowKeys } from "./policy-labels.ts";

export const MAX_TURN_GUARD_MS = 360_000;

let botTurnWallStart: number | null = null;
let clock: () => number = () => Date.now();

export function setMaxTurnGuardClock(fn: () => number): void {
  clock = fn;
}

export function resetMaxTurnGuard(): void {
  botTurnWallStart = null;
}

export function endMaxBotTurn(): void {
  botTurnWallStart = null;
}

function isMaxMenuPolicy(policy: string): boolean {
  return policy === __SERVED_MAX__;
}

/** True when the Max wall-time guard has already fired this turn. */
export function maxTurnGuardFired(menuPolicy: string): boolean {
  if (!isMaxMenuPolicy(menuPolicy)) return false;
  if (botTurnWallStart === null) return false;
  return clock() - botTurnWallStart > MAX_TURN_GUARD_MS;
}

/** Policy passed to the engine for this decision (Max may downgrade to Full strength). */
export function decisionPolicyForMenu(menuPolicy: string, phase: string): string {
  if (!isMaxMenuPolicy(menuPolicy)) return menuPolicy;
  if (phase === "mulligan") return menuPolicy;
  const now = clock();
  if (botTurnWallStart === null) botTurnWallStart = now;
  if (now - botTurnWallStart > MAX_TURN_GUARD_MS) return stripPlanFollowKeys(__SERVED_STRONG__);
  return menuPolicy;
}
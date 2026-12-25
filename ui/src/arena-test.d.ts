export {};

declare global {
  interface Window {
    __arena?: {
      hash(): string;
      canUndo(): boolean;
      canRedo(): boolean;
      botAction(policy: string, seed: string | number | bigint): string;
      botActionValue(policy: string, seed: string | number | bigint): string;
      apply(action: unknown): unknown;
      handInfo(player: string): unknown[];
      boardInfo(player: string): unknown[];
      playerInfo(player: string): {
        evolve_unlocked: boolean;
        super_evolve_unlocked: boolean;
        evolve_unlock_in: number;
        super_evolve_unlock_in: number;
        has_leader_barrier?: boolean;
      };
      full(): unknown;
      legal(): unknown[];
      actions(): unknown[];
      paintMs?: number;
      watchDelayMs(): number;
      humanSide(): "a" | "b" | null;
      policies(): [string, string] | null;
      localBot(): {
        badge: string;
        remote: number;
        backend: "server" | "browser";
        error: string | null;
      };
      botWorker(): {
        enabled: boolean;
        alive: boolean;
        pending: boolean;
        generation: number;
        error: string | null;
      };
      botPool(): {
        size: number;
        alive: number;
        busy: number;
        generation: number;
      };
      tryReplayLog(log: unknown): { ok: true } | { ok: false; error: string };
      armVsBot(opts: { humanSide: "a" | "b"; botPolicy: string }): void;
      setReviewSpec(spec: string | null): void;
      setReviewCores(n: number | null): void;
      reviewSpec(): string;
      testReviewSpec(): string;
      startReview(): void;
      closeReview(): void;
      reviewOpen(): boolean;
      reviewActive(): boolean;
      reviewState(): {
        key: string;
        rows: Array<{
          turn: number;
          startAt: number;
          same: boolean;
          cost: number;
          costText: string;
          note?: string;
          you: string;
          better: string;
          expensive: boolean;
          ms: number;
        }>;
        total: number;
        done: number;
        summary: string;
        running: boolean;
      } | null;
      lineText(
        actions: unknown[],
        snaps: Array<{
          nameOnBoard: (player: "a" | "b", slot: number) => string;
          nameInHand: (player: "a" | "b", pos: number) => string;
          playForm: (player: "a" | "b", pos: number) => string | null;
          modeName: (index: number) => string | null;
          cardName: (id: string) => string;
        }>,
      ): string;
      describeLogActions(log: {
        seed: string;
        deckA: Record<string, number>;
        deckB: Record<string, number>;
        first: string;
        actions: unknown[];
      }): Array<{ kind: string; text: string }>;
      setSessionBotPolicy(spec: string): void;
      benchResult(): unknown | null;
      reseed(seed: string | number | bigint): void;
      exportLog(): unknown;
      exportPositionLog(): unknown;
      loadLog(log: unknown): void;
      setCheckpoint(): void;
      restoreCheckpoint(): boolean;
      reroll(): boolean;
      rerollSeed(seed: string | number | bigint, n: number): string;
      namedCounterValue(inst: { kind: string; countdown: number | null; vars: Record<string, number> }): number | null;
      rematchSame(): void;
      savedPosition(): {
        name?: string;
        turn?: number;
        savedAt?: string;
        actions: unknown[];
      } | null;
      mountNamedCounter(vars: Record<string, number>): string;
      debugGrantCantAttackLeader(player: string, slot: number): void;
      catalogIds(): string[];
      cardText(id: string): {
        id: string;
        name: string;
        text: string;
        crests?: Array<{
          id: string;
          name: string;
          text: string;
          faith: boolean;
          grantedBy?: string;
        }>;
        grantedBy?: string;
        forms?: Array<{ kind: string; cost: number; printed: string }>;
      };
      spotlightLog(): Array<{
        card: string;
        form: "normal" | { enhance: number } | { accelerate: number } | { crystallize: number };
        shownAt: number;
        hiddenAt: number;
      }>;
      spotlightEnqueue(events: unknown[]): void;
      turnPings(): number;
      playTurnPing(): void;
      captures(): { waiting: number; uploaded: number; lastError: string | null };
      flushCaptures(): Promise<void>;
      storeCaptureNow(): Promise<void>;
      captureBotMeta(): Array<{
        ply: number;
        backend: "worker" | "worker-retry" | "main" | "server";
        ms: number | null;
        value: number | null;
        error?: string;
      }>;
      runtimeBotPolicy(): string;
      decisionPolicyForMenu(menuPolicy: string, phase: string): string;
      setMaxTurnGuardClock(fn: () => number): void;
      resetMaxTurnGuard(): void;
      servedMax(): string;
      servedStrong(): string;
      lastBestofCounters(): {
        plans: number;
        steps_followed: number;
        divergences: number;
        replans: number;
        planning_closed: boolean;
      } | null;
      lastBestofTiming(): {
        via: string;
        totalMs: number;
        planningMs: number;
        followingMs: number;
        searchMs: number;
        planSteps: Array<{
          plan: number;
          step: number;
          serialMs: number;
          worldsMs: number;
          worldTimes: number[];
          busyMs: number;
          workers: number;
        }>;
        judges: Array<{ plan: number; ms: number; worldTimes: number[]; parallel: boolean }>;
      } | null;
      setSabotageSwapPlanSeeds(on: boolean): void;
      setForceSerialBestof(on: boolean): void;
      setTestGuardAfterPlanSteps(n: number): void;
      setLookAheadEnabled(on: boolean): void;
      setSabotageLookAhead(on: boolean): void;
      setSabotageSharedLookEpoch(on: boolean): void;
      lastLookAhead(): { ahead: number; aheadUsed: number };
      runLookAheadFakePool(opts: {
        W: number;
        home?: number;
        policy: string;
        worldDelayMs?: number[];
        aheadDelayMs?: number[];
        batches: Array<{
          stage: number;
          planSeed: string;
          plans: unknown[][];
          tasks: Array<{ stage: number; plan: number; world: number }>;
        }>;
        endAfter?: number;
        failAhead?: boolean;
      }): Promise<{
        provided: number[][];
        started: Array<{
          worker: number;
          kind: string;
          world: number;
          planJson: string;
          planSeed: string;
          ahead: boolean;
        }>;
        ahead: number;
        aheadUsed: number;
        ms: number;
        action: unknown;
      }>;
      autoBotCores(): number;
      lastBestofTrace(): {
        via: string;
        action: unknown;
        plans: Array<{
          plan: number;
          firstAction: unknown;
          steps: Array<{ view_key: string; action: unknown }>;
          value: number;
          complete: boolean;
        }>;
        kept: number | null;
      } | null;
      lastPlansTrace(): {
        via: string;
        action: unknown;
        lookMs?: number;
        roundsMs?: number;
        ahead?: number;
        aheadUsed?: number;
      } | null;
      benchDecideAtPosition(
        body: {
          seed: string;
          deckA: string;
          deckB: string;
          first: string;
          actions: unknown[];
          hash: string;
        },
        policy: string,
        botSeed: string,
        cores: number,
        opts?: { forcePool?: boolean },
      ): Promise<{ actionJson: string; ms: number }>;
      benchPlayBotTurn(
        body: {
          seed: string;
          deckA: string;
          deckB: string;
          first: string;
          actions: unknown[];
          hash: string;
        },
        policy: string,
        botSeed: string,
        cores: number,
        botSide: string,
      ): Promise<{
        ms: number;
        decisions: Array<{
          action: unknown;
          ms: number;
          via: string;
          kept: number | null;
          counters: {
            plans: number;
            steps_followed: number;
            divergences: number;
            replans: number;
            planning_closed: boolean;
          } | null;
          planValues: Array<{ plan: number; value: number; complete: boolean }>;
          searchMs: number;
          lookMs: number;
          roundsMs: number;
          ahead?: number;
          aheadUsed?: number;
        }>;
      }>;
    };
  }
}

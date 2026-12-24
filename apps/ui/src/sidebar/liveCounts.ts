// The sidebar's counts as the engine holds them: `job.counts`, read again
// after a pause in the events that change one, at the latest a second into a
// burst of them (ARCHITECTURE §9.4). One read runs at a time, a failed one is
// tried again with a growing wait, and nothing is read while the engine is away.

import { type Accessor, createEffect, createSignal, on, onCleanup } from "solid-js";

import type { CountsResult, EngineApi } from "../engine/rpc.gen";
import { LinkError } from "../engine/errors";
import type { Scheduler } from "../engine/scheduler";
import type { EngineTransport } from "../engine/transport";
import { changesCounts } from "./countEvents";
import { type Counts, countsFromResult, sameCounts } from "./counts";

const PAUSE_MS = 150;
const BURST_MAX_MS = 1000;
const RETRY_FIRST_MS = 1000;
const RETRY_MAX_MS = 30_000;

export interface CountsLink {
  isConnected: Accessor<boolean>;
  scheduler: Scheduler;
}

interface Reads {
  read: () => Promise<CountsResult>;
  scheduler: Scheduler;
  onCounts: (result: CountsResult) => void;
  onFailure: (error: unknown) => void;
}

/** The call lost its engine, which the connection change and the reconnect read answer, in whatever order the shell reports them. */
function isCutOff(error: unknown): boolean {
  return error instanceof LinkError && (error.failure.kind === "closed" || error.failure.kind === "notConnected");
}

/** Decides when to read: one at a time, after the events' pause, again after a failure, never while away. */
class CountsReads {
  private readonly io: Reads;
  private cancelPause: (() => void) | undefined;
  private cancelBurst: (() => void) | undefined;
  private cancelRetry: (() => void) | undefined;
  private retryDelay = RETRY_FIRST_MS;
  private started = 0;
  private applied = 0;
  private isReading = false;
  private isDirty = false;
  private isAway = false;
  private isStopped = false;

  constructor(io: Reads) {
    this.io = io;
  }

  /** An event that changes a count. */
  heard(): void {
    if (this.isAway || this.isStopped || this.cancelRetry !== undefined) {
      return;
    }
    if (this.isReading) {
      this.isDirty = true;
      return;
    }
    this.cancelPause?.();
    this.cancelPause = this.io.scheduler.after(PAUSE_MS, () => this.read());
    this.cancelBurst ??= this.io.scheduler.after(BURST_MAX_MS, () => this.read());
  }

  /** The engine is reachable again, or was at the start. */
  back(): void {
    this.isAway = false;
    this.read();
  }

  away(): void {
    this.isAway = true;
    this.isReading = false;
    this.isDirty = false;
    this.retryDelay = RETRY_FIRST_MS;
    this.stopWaiting();
  }

  stop(): void {
    this.isStopped = true;
    this.stopWaiting();
  }

  private stopWaiting(): void {
    for (const cancel of [this.cancelPause, this.cancelBurst, this.cancelRetry]) {
      cancel?.();
    }
    this.cancelPause = this.cancelBurst = this.cancelRetry = undefined;
  }

  private read(): void {
    this.stopWaiting();
    this.isReading = true;
    this.isDirty = false;
    this.started += 1;
    const mine = this.started;
    this.io.read().then(
      (result) => this.answered(mine, result),
      (error: unknown) => this.failed(mine, error),
    );
  }

  private answered(mine: number, result: CountsResult): void {
    if (this.isStopped) {
      return;
    }
    if (mine > this.applied) {
      this.applied = mine;
      this.io.onCounts(result);
    }
    if (mine === this.started) {
      this.retryDelay = RETRY_FIRST_MS;
      this.isReading = false;
      if (this.isDirty) {
        this.read();
      }
    }
  }

  private failed(mine: number, error: unknown): void {
    if (this.isStopped || this.isAway || mine !== this.started) {
      return;
    }
    this.isReading = false;
    this.isDirty = false;
    if (isCutOff(error)) {
      return;
    }
    this.io.onFailure(error);
    this.cancelRetry = this.io.scheduler.after(this.retryDelay, () => this.read());
    this.retryDelay = Math.min(this.retryDelay * 2, RETRY_MAX_MS);
  }
}

/** What the window is told of the reads: one failed, and the next one answered. */
export interface CountsReport {
  failed: (error: unknown) => void;
  recovered: () => void;
}

/** `null` until the engine's first answer; a failed read leaves the last numbers and is reported. */
export function createLiveCounts(api: Pick<EngineApi, "jobCounts">, transport: EngineTransport, link: CountsLink, report: CountsReport): Accessor<Counts | null> {
  const [counts, setCounts] = createSignal<Counts | null>(null, {
    equals: (left, right) => left === right || (left !== null && right !== null && sameCounts(left, right)),
  });
  const onCounts = (result: CountsResult) => {
    setCounts(countsFromResult(result));
    report.recovered();
  };
  const reads = new CountsReads({ read: () => api.jobCounts(), scheduler: link.scheduler, onCounts, onFailure: report.failed });
  onCleanup(transport.listen((notification) => changesCounts(notification) && reads.heard()));
  createEffect(on(link.isConnected, (isConnected) => (isConnected ? reads.back() : reads.away())));
  onCleanup(() => reads.stop());
  return counts;
}

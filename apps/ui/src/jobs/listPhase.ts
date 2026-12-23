// Where the list's reads stand: reading, ready, or stopped by a failure that
// is tried again after a delay that grows, or by a refusal that would come
// again for the same params and so is not (FEATURES §5 "Job list").

import { createBackoff } from "../detail/retry";
import type { Scheduler } from "../engine/scheduler";
import { failureOf, type ReadFailure } from "./listRead";

export type WindowPhase = "reading" | "ready" | "failed" | "refused";

export class ReadPhase {
  private readonly scheduler: Scheduler;
  private current: WindowPhase = "ready";
  /** Whether the read from the top under way has brought a page, so a retry goes back to ready rather than reading. */
  private hasPage = false;
  private lastFailure: ReadFailure | null = null;
  private backoff = createBackoff();
  private cancelRetry: () => void = () => undefined;

  constructor(scheduler: Scheduler) {
    this.scheduler = scheduler;
  }

  get phase(): WindowPhase {
    return this.current;
  }

  get failure(): ReadFailure | null {
    return this.lastFailure;
  }

  get isStopped(): boolean {
    return this.current === "failed" || this.current === "refused";
  }

  /** A read from the top begins: what failed before is forgotten. */
  begin(isNothing: boolean): void {
    this.cancelRetry();
    this.current = isNothing ? "ready" : "reading";
    this.hasPage = false;
    this.lastFailure = null;
  }

  /** A page came: the delays between tries start again. */
  ready(): void {
    this.current = "ready";
    this.hasPage = true;
    this.backoff = createBackoff();
  }

  /** Returns the failure; `retry` runs after the delay for one worth trying again. */
  fail(error: unknown, retry: () => void): ReadFailure {
    const failure = failureOf(error);
    if (failure.kind === "cursor") {
      return failure;
    }
    this.lastFailure = failure;
    this.current = failure.kind === "failed" ? "failed" : "refused";
    if (failure.kind === "failed") {
      this.cancelRetry = this.scheduler.after(this.backoff(), () => {
        this.current = this.hasPage ? "ready" : "reading";
        this.lastFailure = null;
        retry();
      });
    }
    return failure;
  }

  /** A check of what events touched failed, or answered again; returns whether that changed what the list says. */
  note(error: unknown): boolean {
    if (error !== null) {
      this.lastFailure = failureOf(error);
      return true;
    }
    const isCleared = this.current === "ready" && this.lastFailure !== null;
    this.lastFailure = isCleared ? null : this.lastFailure;
    return isCleared;
  }

  stop(): void {
    this.cancelRetry();
  }
}

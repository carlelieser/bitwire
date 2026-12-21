// What happens on its own between calls: downloads progress and finish, and
// waiting jobs retry on time, so live behavior can be watched.

import type { JobProgress, JobView } from "../engine/rpc.gen";
import type { EventBus } from "./events";
import type { FakeJobs } from "./fakeJobs";

const MB = 1_000_000;
const CONNECTIONS = 4;
/** A retry that runs this long fails again. */
const RETRY_RUNS_SECONDS = 8;
const RETRY_WAIT_SECONDS = 30;

export class Simulation {
  private readonly jobs: FakeJobs;
  private readonly bus: EventBus;
  private readonly retrying: ReadonlySet<string>;
  /** When each retrying job that runs fails again. */
  private readonly failsAt = new Map<string, number>();

  constructor(jobs: FakeJobs, bus: EventBus, retrying: readonly string[]) {
    this.jobs = jobs;
    this.bus = bus;
    this.retrying = new Set(retrying);
  }

  /** One second passes; `now` is Unix seconds. */
  tick(now: number): void {
    const progress: JobProgress[] = [];
    for (const entry of this.jobs.all()) {
      this.advance(entry, now, progress);
    }
    if (progress.length > 0) {
      this.bus.emit("job.progress", { jobs: progress });
    }
  }

  private advance(entry: JobView, now: number, progress: JobProgress[]): void {
    if (entry.state === "queued" && this.jobs.starting.delete(entry.id)) {
      this.jobs.change(entry.id, { state: "active", startedAt: now });
    } else if (entry.state === "active") {
      this.download(entry, now, progress);
    } else if (entry.state === "waiting" && this.isRetryDue(entry, now)) {
      this.failsAt.set(entry.id, now + RETRY_RUNS_SECONDS);
      this.jobs.change(entry.id, { state: "active", retryAt: undefined, startedAt: now });
    }
  }

  private isRetryDue(entry: JobView, now: number): boolean {
    return this.retrying.has(entry.id) && entry.retryAt !== undefined && entry.retryAt <= now;
  }

  private download(entry: JobView, now: number, progress: JobProgress[]): void {
    const failsAt = this.failsAt.get(entry.id);
    if (failsAt !== undefined && failsAt <= now) {
      this.failsAt.delete(entry.id);
      this.jobs.change(entry.id, { state: "waiting", retryAt: now + RETRY_WAIT_SECONDS, startedAt: undefined });
      return;
    }
    const bytesPerSecond = speedOf(entry.id);
    const total = entry.totalBytes;
    const completedBytes = total === undefined ? entry.completedBytes + bytesPerSecond : Math.min(total, entry.completedBytes + bytesPerSecond);
    if (total !== undefined && completedBytes >= total) {
      this.jobs.change(entry.id, { state: "complete", completedBytes, completedAt: now, startedAt: undefined, position: undefined });
      return;
    }
    this.jobs.quietly(entry.id, { completedBytes });
    progress.push({ id: entry.id, bytesPerSecond, completedBytes, connections: CONNECTIONS, ...(total === undefined ? {} : { totalBytes: total }) });
  }
}

/** A steady, distinct speed per job. */
export function speedOf(id: string): number {
  return (1 + (Number(id.slice(1)) % 4)) * 1.5 * MB;
}

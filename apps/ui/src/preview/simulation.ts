// What happens on its own between calls: downloads progress and finish, and
// waiting jobs retry on time, so live behavior can be watched.

import type { JobErrorView, JobProgress, JobView } from "../engine/rpc.gen";
import type { EventBus } from "./events";
import { isHashed, judge } from "./fakeChecksums";
import type { FakeJobs } from "./fakeJobs";
import type { SampleJobs } from "./jobs";

const MB = 1_000_000;
const CONNECTIONS = 4;
/** A retry that runs this long fails again. */
const RETRY_RUNS_SECONDS = 8;
const RETRY_WAIT_SECONDS = 30;
/** A file is hashed in this many seconds. */
const VERIFY_SECONDS = 5;

export class Simulation {
  private readonly jobs: FakeJobs;
  private readonly bus: EventBus;
  private readonly retrying: ReadonlySet<string>;
  /** When each retrying job that runs fails again. */
  private readonly failsAt = new Map<string, number>();
  /** The failure each retried attempt waited after, which it fails with again (#680). */
  private readonly causes = new Map<string, JobErrorView | undefined>();
  /** Bytes hashed so far by each job that is being verified. */
  private readonly hashed = new Map<string, number>();
  /** Jobs that stay part-way through verifying, so the state can be looked at. */
  private readonly held: ReadonlyMap<string, number>;
  /** Jobs that change between running and paused on every tick. */
  private readonly flipping: ReadonlySet<string>;

  constructor(jobs: FakeJobs, bus: EventBus, sample: Pick<SampleJobs, "retrying" | "held" | "flipping">) {
    this.jobs = jobs;
    this.bus = bus;
    this.retrying = new Set(sample.retrying);
    this.held = new Map(sample.held.map((held) => [held.id, held.verifiedBytes]));
    this.flipping = new Set(sample.flipping);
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
    if (this.flipping.has(entry.id)) {
      this.flip(entry, now);
    } else if (entry.state === "queued" && this.jobs.starting.delete(entry.id)) {
      this.jobs.change(entry.id, { state: "active", startedAt: now });
    } else if (entry.state === "active") {
      this.download(entry, now, progress);
    } else if (entry.state === "waiting" && this.isRetryDue(entry, now)) {
      this.failsAt.set(entry.id, now + RETRY_RUNS_SECONDS);
      this.causes.set(entry.id, entry.lastError);
      this.jobs.change(entry.id, { state: "active", retryAt: undefined, startedAt: now });
    } else if (entry.state === "verifying") {
      this.verify(entry, now, progress);
    }
  }

  private flip(entry: JobView, now: number): void {
    if (entry.state === "active") {
      this.jobs.change(entry.id, { state: "paused", pausedReason: "user", startedAt: undefined });
    } else {
      this.jobs.change(entry.id, { state: "active", pausedReason: undefined, startedAt: now });
    }
  }

  private isRetryDue(entry: JobView, now: number): boolean {
    return this.retrying.has(entry.id) && entry.retryAt !== undefined && entry.retryAt <= now;
  }

  private download(entry: JobView, now: number, progress: JobProgress[]): void {
    const failsAt = this.failsAt.get(entry.id);
    if (failsAt !== undefined && failsAt <= now) {
      this.failsAt.delete(entry.id);
      const lastError = this.causes.get(entry.id);
      this.causes.delete(entry.id);
      this.jobs.change(entry.id, { state: "waiting", retryAt: now + RETRY_WAIT_SECONDS, startedAt: undefined, ...(lastError === undefined ? {} : { lastError }) });
      return;
    }
    const bytesPerSecond = speedOf(entry.id);
    const total = entry.totalBytes;
    const completedBytes = total === undefined ? entry.completedBytes + bytesPerSecond : Math.min(total, entry.completedBytes + bytesPerSecond);
    if (total !== undefined && completedBytes >= total) {
      this.finishDownload(entry, completedBytes, now);
      return;
    }
    this.jobs.quietly(entry.id, { completedBytes });
    progress.push({ id: entry.id, bytesPerSecond, completedBytes, connections: CONNECTIONS, ...(total === undefined ? {} : { totalBytes: total }) });
  }

  /** A file with a checksum to check is hashed before it is complete. */
  private finishDownload(entry: JobView, completedBytes: number, now: number): void {
    if (isHashed(entry.checksums)) {
      this.hashed.set(entry.id, 0);
      this.jobs.change(entry.id, { state: "verifying", completedBytes, startedAt: undefined });
      return;
    }
    this.jobs.change(entry.id, { state: "complete", completedBytes, completedAt: now, startedAt: undefined });
  }

  private verify(entry: JobView, now: number, progress: JobProgress[]): void {
    const held = this.held.get(entry.id);
    const before = this.hashed.get(entry.id);
    if (held !== undefined) {
      progress.push(hashing(entry, held));
    } else if (before !== undefined) {
      const verifiedBytes = before + Math.ceil(entry.completedBytes / VERIFY_SECONDS);
      this.hashed.set(entry.id, verifiedBytes);
      if (verifiedBytes >= entry.completedBytes) {
        this.conclude(entry, now);
      } else {
        progress.push(hashing(entry, verifiedBytes));
      }
    }
  }

  private conclude(entry: JobView, now: number): void {
    this.hashed.delete(entry.id);
    const { checksums, isMismatch } = judge(entry.checksums, now);
    if (isMismatch) {
      this.jobs.change(entry.id, { state: "failed", checksums, error: { kind: "checksum_mismatch" } });
      return;
    }
    this.jobs.change(entry.id, { state: "complete", checksums, completedAt: now });
  }
}

function hashing(entry: JobView, verifiedBytes: number): JobProgress {
  const total = entry.totalBytes === undefined ? {} : { totalBytes: entry.totalBytes };
  return { id: entry.id, bytesPerSecond: 0, completedBytes: entry.completedBytes, connections: 0, verifiedBytes, ...total };
}

/** A steady, distinct speed per job, from the digits its id ends in, as `j12` or `gh2`. */
export function speedOf(id: string): number {
  const digits = Number(/\d+$/u.exec(id)?.[0] ?? "0");
  return (1 + (digits % 4)) * 1.5 * MB;
}

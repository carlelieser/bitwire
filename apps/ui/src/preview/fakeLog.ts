// The fake engine's job logs: what `job.get` returns with `include: ["log"]`.

import type { JobLogView, JobView, LogEntryView, LogLevel, PausedReason } from "../engine/rpc.gen";
import { SLOW_LOG_MS, type SampleJobs } from "./jobs";
import { refused } from "./refusals";

type ConnectionFailed = Extract<LogEntryView, { kind: "connection_failed" }>;

/** The part of an entry that says what happened. */
export type LogEvent = LogEntryView extends infer Entry ? (Entry extends unknown ? Omit<Entry, "seq" | "at" | "level"> : never) : never;

/** A job's log as the scenario writes it. */
export interface LogSeed {
  entries: LogEntryView[];
  hasEarlier: boolean;
}

const QUIET_PAUSES: readonly PausedReason[] = ["user", "all", "queue"];
const WARNINGS: ReadonlySet<string> = new Set(["connection_failed", "retrying", "offline", "host_busy", "checksum_mismatch", "interrupted"]);

/** ARCHITECTURE §8.1: the level each kind has. */
export function levelOf(event: LogEvent): LogLevel {
  if (event.kind === "failed") {
    return "error";
  }
  const isWarning = WARNINGS.has(event.kind) || (event.kind === "paused" && !QUIET_PAUSES.includes(event.reason));
  return isWarning ? "warning" : "info";
}

export function entryOf(seq: number, at: number, event: LogEvent): LogEntryView {
  return { seq, at, level: levelOf(event), ...event } as LogEntryView;
}

/** What a job with no written log has gone through, from where it is now. */
function derived(job: JobView): LogEntryView[] {
  const events: LogEvent[] = [{ kind: "added" }];
  if (job.state !== "queued") {
    events.push({ kind: "started" }, { kind: "downloading", hasRanges: job.hasRanges ?? true, ...(job.totalBytes === undefined ? {} : { totalBytes: job.totalBytes }) });
  }
  if (job.state === "paused") {
    events.push({ kind: "paused", reason: job.pausedReason ?? "user" });
  } else if (job.state === "complete") {
    events.push({ kind: "completed" });
  } else if (job.state === "failed") {
    const detail = job.error?.detail === undefined ? {} : { detail: job.error.detail };
    const error = job.error?.kind === "internal" ? "internal" : "network";
    events.push({ kind: "failed", error, ...(job.error?.message === undefined ? {} : { message: job.error.message }), ...detail });
  }
  return events.map((event, index) => entryOf(index + 1, job.createdAt + index * 2, event));
}

/** What a job that is gaining entries adds, one a second, in turn. */
const GROWTH: readonly LogEvent[] = [
  { kind: "connection_failed", error: "network", message: "cdn2.example.com reset the connection", count: 1, firstAt: 0 },
  { kind: "connection_failed", error: "network", message: "cdn2.example.com timed out", count: 1, firstAt: 0 },
  { kind: "connection_failed", error: "network", message: "cdn4.example.com reset the connection", count: 1, firstAt: 0 },
  { kind: "resumed" },
  { kind: "offline" },
  { kind: "resumed" },
];

function merged(newest: ConnectionFailed, event: LogEvent & { kind: "connection_failed" }): LogEvent {
  return { ...event, count: newest.count + 1, firstAt: newest.firstAt };
}

export class FakeLogs {
  private readonly logs = new Map<string, LogSeed>();
  private readonly growing: readonly string[];
  private readonly unreadable: Set<string>;
  private readonly slow: Set<string>;
  private readonly jobs: (id: string) => JobView | undefined;
  private growth = 0;

  constructor(sample: Pick<SampleJobs, "logs" | "growing" | "unreadable" | "slow">, jobs: (id: string) => JobView | undefined) {
    this.growing = sample.growing ?? [];
    this.unreadable = new Set(sample.unreadable);
    this.slow = new Set(sample.slow);
    this.jobs = jobs;
    for (const [id, seed] of Object.entries(sample.logs ?? {})) {
      this.logs.set(id, { ...seed, entries: [...seed.entries] });
    }
  }

  /** Answers when the log can be read: refuses while it is unreadable, and the first time takes SLOW_LOG_MS when slow. */
  async ready(id: string): Promise<void> {
    if (this.unreadable.has(id)) {
      throw refused({ kind: "internal" }, "The log store could not be read");
    }
    if (this.slow.delete(id)) {
      await new Promise((resolve) => setTimeout(resolve, SLOW_LOG_MS));
    }
  }

  /** The unreadable logs answer from now on. */
  repair(): void {
    this.unreadable.clear();
  }

  /** The log, or only the entries after `after`. */
  get(job: JobView, after: number | undefined): JobLogView {
    const log = this.logs.get(job.id) ?? this.start(job);
    return { hasEarlier: log.hasEarlier, entries: log.entries.filter((entry) => after === undefined || entry.seq > after) };
  }

  /** One second passes; `now` is Unix seconds. */
  tick(now: number): void {
    for (const id of this.growing) {
      const job = this.jobs(id);
      if (job !== undefined) {
        this.append(job, now);
      }
    }
  }

  private append(job: JobView, now: number): void {
    const log = this.logs.get(job.id) ?? this.start(job);
    const event = GROWTH[this.growth % GROWTH.length];
    this.growth += 1;
    if (event !== undefined) {
      this.write(log, now, event);
    }
  }

  /** The engine's rule (ARCHITECTURE §8.1): a failure right after one of its kind replaces it, with a new seq. */
  private write(log: LogSeed, now: number, event: LogEvent): void {
    const seq = (log.entries.at(-1)?.seq ?? 0) + 1;
    const newest = log.entries.at(-1);
    if (event.kind === "connection_failed" && newest?.kind === "connection_failed" && newest.error === event.error) {
      log.entries.pop();
      log.entries.push(entryOf(seq, now, merged(newest, event)));
      return;
    }
    log.entries.push(entryOf(seq, now, event.kind === "connection_failed" ? { ...event, firstAt: now } : event));
  }

  private start(job: JobView): LogSeed {
    const log = { entries: derived(job), hasEarlier: false };
    this.logs.set(job.id, log);
    return log;
  }
}

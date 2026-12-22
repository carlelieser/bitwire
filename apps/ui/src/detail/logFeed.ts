// Keeps one job's log current with `job.get`, one call at a time, asking
// only for the entries after the last it has.

import type { EngineApi, JobLogView, LogEntryView } from "../engine/rpc.gen";
import { EMPTY_LOG, type LogState, mergeLog, newEntries } from "./logModel";

export interface LogWatch {
  id: string;
  /** Refresh period; `null` reads once, for a job nothing is changing. */
  everyMs: number | null;
  /** What the tab already shows of this job, so a new watch asks only for what is newer. */
  from?: LogState;
}

export interface LogListener {
  /** The log after a read that changed it, with the entries that read added; none for a job's first read. */
  onLog: (log: LogState, added: readonly LogEntryView[]) => void;
  /** A read answered, whether or not it changed anything. */
  onRead: () => void;
  onFailure: (error: unknown) => void;
}

function requireLog(log: JobLogView | undefined, id: string): JobLogView {
  if (log === undefined) {
    throw new Error(`job.get for ${id} returned no log`);
  }
  return log;
}

/** A watch that is not polling retries a failed read after the first delay, doubling it each time up to the last. */
export const RETRY_FIRST_MS = 1_000;
export const RETRY_LAST_MS = 30_000;

type Outcome = { log: JobLogView } | { error: unknown };

/** Returns a stop function; nothing is reported after it is called. */
export function watchLog(api: EngineApi, watch: LogWatch, listener: LogListener): () => void {
  let isStopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let retryMs = RETRY_FIRST_MS;
  let log = watch.from ?? EMPTY_LOG;
  let hasRead = watch.from !== undefined;
  const take = (reply: JobLogView) => {
    const added = newEntries(log, reply);
    const next = mergeLog(log, reply);
    if (!hasRead || added.length > 0 || next.hasEarlier !== log.hasEarlier) {
      log = next;
      listener.onLog(log, hasRead ? added : []);
    }
    hasRead = true;
    listener.onRead();
  };
  const attempt = async (): Promise<Outcome> => {
    try {
      const params = { id: watch.id, include: ["log" as const], ...(log.entries.length > 0 ? { logAfter: log.entries[log.entries.length - 1]?.seq } : {}) };
      return { log: requireLog((await api.jobGet(params)).log, watch.id) };
    } catch (error: unknown) {
      return { error };
    }
  };
  const delayAfter = (isFailure: boolean): number | null => {
    if (watch.everyMs !== null) {
      return watch.everyMs;
    }
    if (!isFailure) {
      return null;
    }
    const delay = retryMs;
    retryMs = Math.min(retryMs * 2, RETRY_LAST_MS);
    return delay;
  };
  const read = async () => {
    const outcome = await attempt();
    if (isStopped) {
      return;
    }
    const delay = delayAfter("error" in outcome);
    if (delay !== null) {
      timer = setTimeout(() => void read(), delay);
    }
    if ("log" in outcome) {
      take(outcome.log);
    } else {
      listener.onFailure(outcome.error);
    }
  };
  void read();
  return () => {
    isStopped = true;
    clearTimeout(timer);
  };
}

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

/** Returns a stop function; nothing is reported after it is called. */
export function watchLog(api: EngineApi, watch: LogWatch, listener: LogListener): () => void {
  let isStopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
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
  const read = async () => {
    try {
      const params = { id: watch.id, include: ["log" as const], ...(log.entries.length > 0 ? { logAfter: log.entries[log.entries.length - 1]?.seq } : {}) };
      const job = await api.jobGet(params);
      if (!isStopped) {
        take(requireLog(job.log, watch.id));
      }
    } catch (error: unknown) {
      if (!isStopped) {
        listener.onFailure(error);
      }
    }
    if (!isStopped && watch.everyMs !== null) {
      timer = setTimeout(() => void read(), watch.everyMs);
    }
  };
  void read();
  return () => {
    isStopped = true;
    clearTimeout(timer);
  };
}

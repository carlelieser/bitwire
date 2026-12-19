// Keeps one job's live detail current with `job.get`, one call at a time.

import type { EngineApi, JobView } from "../engine/rpc.gen";

export interface Watch {
  id: string;
  /** Refresh period; `null` reads once, for a job nothing is changing. */
  everyMs: number | null;
}

export interface Listener {
  onJob: (job: JobView) => void;
  onFailure: (error: unknown) => void;
}

/** Returns a stop function; nothing is reported after it is called. */
export function watchJob(api: EngineApi, watch: Watch, listener: Listener): () => void {
  let isStopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const report = (tell: () => void) => {
    if (!isStopped) {
      tell();
    }
  };
  const read = async () => {
    try {
      const job = await api.jobGet({ id: watch.id, include: ["segments", "connections"] });
      report(() => listener.onJob(job));
    } catch (error: unknown) {
      report(() => listener.onFailure(error));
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

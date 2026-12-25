// Fills a JobTable from `job.list` and keeps it current from events.
// Events that arrive while the list loads wait, then apply on top of it,
// so a change made during loading is never lost. A load that fails is
// tried again after a growing delay, and at once when the engine
// connection returns (FEATURES "Empty states"), or when it was lost with
// an older connection than the window's (#373).

import { createBackoff } from "../detail/retry";
import { LinkError } from "../engine/errors";
import type { EngineApi, JobListParams, JobView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import type { Change, JobTable } from "./table";

const PAGE = 1000;

/** Every job that `filter` keeps, page after page. */
export async function loadAll(api: EngineApi, filter: Pick<JobListParams, "states"> = {}): Promise<JobView[]> {
  const jobs: JobView[] = [];
  let cursor: string | undefined;
  do {
    const page = await api.jobList(cursor === undefined ? { ...filter, limit: PAGE } : { ...filter, limit: PAGE, cursor });
    jobs.push(...page.jobs);
    cursor = page.nextCursor;
  } while (cursor !== undefined);
  return jobs;
}

export interface SyncListener {
  /** What an event, or a load (`null`), did to the table. */
  changed: (change: Change, notification: EngineNotification | null) => void;
  /** A load failed and will be tried again; `null` when one answers after a failure. */
  failed?: (error: unknown) => void;
  /** Waits `ms` before a load is tried again; a test passes its own. */
  delay?: (ms: number) => Promise<void>;
}

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

export class JobSync {
  private readonly api: EngineApi;
  private readonly table: JobTable;
  private readonly listener: SyncListener;
  /** Events held while a load runs; `null` once live. */
  private pending: EngineNotification[] | null = [];
  private isFailing = false;
  private isStopped = false;
  /** Ends the wait before the next try, when the connection returns. */
  private wake: () => void = () => undefined;
  private stopListening: () => void = () => undefined;
  private stopWatching: () => void = () => undefined;

  constructor(api: EngineApi, table: JobTable, listener: SyncListener) {
    this.api = api;
    this.table = table;
    this.listener = listener;
  }

  /** Listens first, then loads, so nothing between the two is missed; resolves once a load answers. */
  async start(transport: EngineTransport): Promise<void> {
    this.stopListening = transport.listen((notification) => this.receive(notification));
    this.stopWatching = transport.watch((change) => change.kind === "connected" && this.wake());
    await this.reload();
  }

  stop(): void {
    this.isStopped = true;
    this.stopListening();
    this.stopWatching();
    this.wake();
  }

  private receive(notification: EngineNotification): void {
    if (this.pending !== null) {
      this.pending.push(notification);
      return;
    }
    const change = this.table.apply(notification);
    if (change !== "none") {
      this.listener.changed(change, notification);
    }
    if (change === "resync") {
      void this.reload();
    }
  }

  /** Loads until a load answers or the sync stops. Each try holds only the events after it began: those before are in its answer. */
  private async reload(): Promise<void> {
    const nextDelay = createBackoff();
    while (!this.isStopped) {
      this.pending = [];
      try {
        this.loaded(await loadAll(this.api));
        return;
      } catch (error: unknown) {
        if (error instanceof LinkError && error.isStale) {
          continue;
        }
        this.report(error);
      }
      if (this.isStopped) {
        return;
      }
      await this.pause(nextDelay());
    }
  }

  private loaded(jobs: JobView[]): void {
    if (this.isStopped) {
      return;
    }
    this.table.load(jobs);
    const held = this.pending ?? [];
    this.pending = null;
    if (this.isFailing) {
      this.isFailing = false;
      this.listener.failed?.(null);
    }
    this.listener.changed("membership", null);
    held.forEach((notification) => this.receive(notification));
  }

  private report(error: unknown): void {
    if (!this.isStopped) {
      this.isFailing = true;
      this.listener.failed?.(error);
    }
  }

  private pause(ms: number): Promise<void> {
    return new Promise((resolve) => {
      this.wake = resolve;
      void (this.listener.delay ?? sleep)(ms).then(resolve);
    });
  }
}

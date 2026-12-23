// Fills a JobTable from `job.list` and keeps it current from events.
// Events that arrive while the list loads wait, then apply on top of it,
// so a change made during loading is never lost.

import type { EngineApi, JobListParams, JobView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { PAGE } from "./listRead";
import type { Change, JobTable } from "./table";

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

export class JobSync {
  private readonly api: EngineApi;
  private readonly table: JobTable;
  private readonly changed: (change: Change, notification: EngineNotification | null) => void;
  /** Events held while a load runs; `null` once live. */
  private pending: EngineNotification[] | null = [];
  private stopListening: () => void = () => undefined;

  constructor(api: EngineApi, table: JobTable, changed: (change: Change, notification: EngineNotification | null) => void) {
    this.api = api;
    this.table = table;
    this.changed = changed;
  }

  /** Listens first, then loads, so nothing between the two is missed. */
  async start(transport: EngineTransport): Promise<void> {
    this.stopListening = transport.listen((notification) => this.receive(notification));
    await this.reload();
  }

  stop(): void {
    this.stopListening();
  }

  private receive(notification: EngineNotification): void {
    if (this.pending !== null) {
      this.pending.push(notification);
      return;
    }
    const change = this.table.apply(notification);
    if (change !== "none") {
      this.changed(change, notification);
    }
    if (change === "resync") {
      void this.reload();
    }
  }

  private async reload(): Promise<void> {
    this.pending ??= [];
    const jobs = await loadAll(this.api);
    this.table.load(jobs);
    const held = this.pending;
    this.pending = null;
    this.changed("rows", null);
    for (const notification of held) {
      this.receive(notification);
    }
  }
}

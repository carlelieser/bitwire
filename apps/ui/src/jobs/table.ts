// Every job the window knows, kept current from engine events: what the
// sidebar counts, the selection's details, and the add dialog's duplicate
// check read. The list's order and filters are the engine's (listWindow.ts).

import type { JobProgress, JobStateEvent, JobView } from "../engine/rpc.gen";
import type { EngineNotification } from "../engine/transport";
import { linkWithoutLogin } from "../request/signIn";
import { progressRow, putRow, readRow, stateRow } from "./rowUpdates";
import type { Row } from "./tableOrder";

export type { Direction, Row, Sort, SortKey } from "./tableOrder";

/** What an event did to the table: nothing, a job's row, or lost events that call for a reload. */
export type Change = "none" | "rows" | "resync";

export class JobTable {
  private rows = new Map<string, Row>();
  /** Each input's first job, built when first asked and dropped when a job comes, goes, or changes; progress leaves it. */
  private byInput: Map<string, string> | undefined;

  /** Replaces every job, as after `job.list`. */
  load(jobs: readonly JobView[]): void {
    const before = this.rows;
    this.byInput = undefined;
    this.rows = new Map(jobs.map((job) => [job.id, { ...readRow(job, before.get(job.id)), speed: 0, connections: 0 }]));
  }

  /** Every job the table knows. */
  *jobs(): Generator<JobView> {
    for (const row of this.rows.values()) {
      yield row.job;
    }
  }

  row(id: string): Row | undefined {
    return this.rows.get(id);
  }

  /** The job added with `input`, compared as the engine writes URLs: without the login a link holds, which the job keeps apart. */
  withInput(input: string): Row | undefined {
    const link = linkWithoutLogin(input);
    const written = URL.parse(link)?.href ?? link;
    this.byInput ??= this.inputIndex();
    const id = this.byInput.get(written);
    return id === undefined ? undefined : this.rows.get(id);
  }

  private inputIndex(): Map<string, string> {
    const index = new Map<string, string>();
    this.rows.forEach((row, id) => index.has(row.job.input) || index.set(row.job.input, id));
    return index;
  }

  apply(notification: EngineNotification): Change {
    const params = notification.params as Record<string, unknown>;
    switch (notification.method) {
      case "job.added":
      case "job.updated":
        return this.put(params["job"] as JobView, putRow);
      case "job.state":
        return this.put((params as unknown as JobStateEvent).job, stateRow);
      case "job.removed":
        return this.remove(params["id"] as string);
      case "job.progress":
        return this.progress(params["jobs"] as JobProgress[]);
      case "events.resync":
        return "resync";
      default:
        return "none";
    }
  }

  private put(job: JobView, change: (job: JobView, existing: Row | undefined) => Row): Change {
    this.byInput = undefined;
    this.rows.set(job.id, change(job, this.rows.get(job.id)));
    return "rows";
  }

  private remove(id: string): Change {
    if (!this.rows.delete(id)) {
      return "none";
    }
    this.byInput = undefined;
    return "rows";
  }

  private progress(updates: readonly JobProgress[]): Change {
    let change: Change = "none";
    for (const update of updates) {
      const row = this.rows.get(update.id);
      if (row !== undefined) {
        this.rows.set(update.id, progressRow(row, update));
        change = "rows";
      }
    }
    return change;
  }
}

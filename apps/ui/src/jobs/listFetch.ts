// The rows the job list reads by id: those in and near view that it does
// not hold, each asked for once at a time, under the list's query.

import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { ListParams } from "./listQuery";
import { PAGE, readRows } from "./listRead";
import type { WindowRows } from "./listRows";

/** Rows read on each side of those in view. */
const MARGIN = 50;

export class RowFetch {
  private readonly api: EngineApi;
  private readonly held: WindowRows;
  private readonly fetching = new Set<string>();

  constructor(api: EngineApi, held: WindowRows) {
    this.api = api;
    this.held = held;
  }

  /** Forgets reads under way: their answers are for a list read before. */
  clear(): void {
    this.fetching.clear();
  }

  /** The ids in and near `range`. */
  band(range: { first: number; last: number }): string[] {
    return this.held.ids().slice(Math.max(0, range.first - MARGIN), range.last + MARGIN + 1);
  }

  /** Rows near `range` the window does not hold and is not already reading. */
  missing(range: { first: number; last: number }): string[] {
    return this.band(range).filter((id) => this.held.row(id) === undefined && !this.fetching.has(id)).slice(0, PAGE);
  }

  /**
   * Reads the rows and holds those that came; a named job that did not come
   * left the list since its id was read. `isCurrent` says whether the answer
   * is still wanted. Returns the failure of the read, if it failed.
   */
  async read(params: ListParams, ids: readonly string[], isCurrent: () => boolean): Promise<{ error: unknown } | null> {
    ids.forEach((id) => this.fetching.add(id));
    const outside = ids.filter((id) => this.held.isOutside(id));
    const listed = ids.filter((id) => !this.held.isOutside(id));
    try {
      /** A job marked outside the list no longer matches its query, so its row is read by id alone. */
      const jobs = [...(await readRows(this.api, params, listed)), ...(await readRows(this.api, { sort: params.sort }, outside))];
      if (isCurrent()) {
        this.take(ids, jobs);
      }
      return null;
    } catch (error: unknown) {
      ids.forEach((id) => this.fetching.delete(id));
      return { error };
    }
  }

  /** A job marked outside the list that its id alone no longer finds is gone from the engine: it leaves the list and the selection. */
  private take(ids: readonly string[], jobs: readonly JobView[]): void {
    const found = new Set(jobs.map((job) => job.id));
    this.held.take(jobs);
    ids.forEach((id) => this.fetching.delete(id));
    ids.filter((id) => !found.has(id)).forEach((id) => (this.held.isOutside(id) ? this.held.remove(id) : this.held.leave(id)));
  }
}

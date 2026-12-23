// The rows the job list reads by id: those in and near view that it does
// not hold, each asked for once at a time, under the list's query.

import type { JobView } from "../engine/rpc.gen";
import type { ListParams } from "./listQuery";
import { type ListSource, readRows } from "./listRead";
import type { WindowRows } from "./listRows";

export class RowFetch {
  private readonly source: ListSource;
  private readonly held: WindowRows;
  private readonly fetching = new Set<string>();

  constructor(source: ListSource, held: WindowRows) {
    this.source = source;
    this.held = held;
  }

  /** Forgets reads under way: their answers are for a list read before. */
  clear(): void {
    this.fetching.clear();
  }

  /** The ids in and near `range`. */
  band(range: { first: number; last: number }): string[] {
    const margin = this.source.sizes.margin;
    return this.held.ids().slice(Math.max(0, range.first - margin), range.last + margin + 1);
  }

  /** Rows near `range` the window does not hold, or holds from before a read from the top, and marked rows kept from before one, that it is not already reading. */
  missing(range: { first: number; last: number }): string[] {
    const isWanted = (id: string) => this.held.row(id) === undefined || this.held.isStale(id);
    const wanted = new Set([...this.held.staleMarked(), ...this.band(range).filter(isWanted)]);
    return [...wanted].filter((id) => !this.fetching.has(id)).slice(0, this.source.sizes.page);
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
      const jobs = [...(await readRows(this.source, params, listed)), ...(await readRows(this.source, { sort: params.sort }, outside))];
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

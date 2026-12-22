// `job.list` over a list too long to hold as jobs, for scale tests of the
// job list: jobs j1 to jN, newest first as the default order lists them,
// made only when a read names them. Every call is recorded; the search,
// the filters, and the sort are not applied.

import type { EngineApi, JobListParams, ListResult } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";

export class SyntheticList {
  readonly calls: JobListParams[] = [];
  readonly api: EngineApi;
  private readonly count: number;
  private answered = 0;

  constructor(count: number) {
    this.count = count;
    this.api = { jobList: (params?: JobListParams) => this.list(params ?? {}) } as unknown as EngineApi;
  }

  /** Calls made and answered, for a drain to tell work still moving from work done. */
  get activity(): number {
    return this.calls.length + this.answered;
  }

  /** The job at `index` of the order. */
  idAt(index: number): string {
    return `j${this.count - index}`;
  }

  private async list(params: JobListParams): Promise<ListResult> {
    this.calls.push(params);
    await Promise.resolve();
    this.answered += 1;
    return params.ids === undefined ? this.page(params) : this.named(params.ids, params.fields === "ids");
  }

  private page(params: JobListParams): ListResult {
    const start = params.cursor === undefined ? 0 : Number(params.cursor);
    const end = Math.min(this.count, start + (params.limit ?? 100));
    const ids = Array.from({ length: end - start }, (_, offset) => this.idAt(start + offset));
    const next = end < this.count ? { nextCursor: String(end) } : {};
    const total = params.cursor === undefined ? { total: this.count } : {};
    return params.fields === "ids" ? { jobs: [], ids, ...next, ...total } : { jobs: ids.map((id) => job(id)), ...next, ...total };
  }

  private named(ids: readonly string[], isIdsOnly: boolean): ListResult {
    const known = ids.filter((id) => Number(id.slice(1)) >= 1 && Number(id.slice(1)) <= this.count);
    const ordered = [...known].sort((left, right) => Number(right.slice(1)) - Number(left.slice(1)));
    return isIdsOnly ? { jobs: [], ids: ordered } : { jobs: ordered.map((id) => job(id)) };
  }
}

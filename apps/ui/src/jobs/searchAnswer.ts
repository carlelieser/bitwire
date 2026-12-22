// The ids the engine named for a query, kept as the reads of it come in:
// each page shows as it arrives, and the answer is exact once the last is in.

import type { EngineApi } from "../engine/rpc.gen";
import type { ReadPlan } from "./searchEvents";
import { type AddedWindow, readPages } from "./searchRead";
import type { SearchScope } from "./searchState";

export class SearchAnswer {
  private readonly api: EngineApi;
  private readonly onChange: () => void;
  /** The ids of the last complete read, kept current by events; `null` before the first. */
  private ids: Set<string> | null = null;
  /** The ids of the pages that came so far in a read that is not done. */
  private arriving: Set<string> | null = null;
  /** Ids removed during a read, which its pages may still name. */
  private gone = new Set<string>();

  constructor(api: EngineApi, onChange: () => void) {
    this.api = api;
    this.onChange = onChange;
  }

  /** Whether a complete read is in: partial pages alone are not. */
  get isComplete(): boolean {
    return this.ids !== null;
  }

  /** Whether the pages of a read are arriving. */
  get isArriving(): boolean {
    return this.arriving !== null;
  }

  /** What the first page of a read has to show, or more: the complete answer so far and the pages that came; `null` before any. */
  visible(): Set<string> | null {
    if (this.ids === null && this.arriving === null) {
      return null;
    }
    const ids = new Set(this.ids);
    this.arriving?.forEach((id) => ids.add(id));
    return ids;
  }

  /** A new query has no answer. */
  clear(): void {
    this.ids = null;
    this.arriving = null;
  }

  /** The engine refused the query: its answer is no jobs. */
  refuse(): void {
    this.ids = new Set();
    this.arriving = null;
  }

  beginRead(): void {
    this.gone = new Set();
  }

  /** A read failed: what its pages brought is not an answer. */
  abandon(): void {
    this.arriving = null;
  }

  /** A removed job leaves the answer; returns whether it was in what shows. */
  drop(id: string): boolean {
    this.gone.add(id);
    const isShown = this.ids?.has(id) === true || this.arriving?.has(id) === true;
    this.ids?.delete(id);
    this.arriving?.delete(id);
    return isShown;
  }

  /** Reads all of the answer; each page shows as it comes, and the last makes the answer exact. */
  async readAll(scope: SearchScope, isCurrent: () => boolean): Promise<void> {
    const found = new Set<string>();
    this.arriving = found;
    await this.pages(scope, {}, isCurrent);
    if (isCurrent()) {
      this.settle(found);
    }
  }

  /** Reads the jobs added since a time, which join the answer, and each changed job, from the second it was added in. */
  async readChanges(plan: Extract<ReadPlan, { kind: "changes" }>, scope: SearchScope, isCurrent: () => boolean): Promise<void> {
    const ids = this.ids;
    if (ids === null) {
      return this.readAll(scope, isCurrent);
    }
    const added = new Set<string>();
    this.arriving = added;
    if (plan.addedSince !== undefined) {
      await this.pages(scope, { addedSince: plan.addedSince }, isCurrent);
    }
    for (const [id, createdAt] of plan.changed) {
      const found = await this.window(scope, { addedSince: createdAt, addedBefore: createdAt + 1 }, isCurrent);
      this.setMember(id, found.has(id));
    }
    if (isCurrent()) {
      added.forEach((id) => ids.add(id));
      this.settle(ids);
    }
  }

  private setMember(id: string, isMember: boolean): void {
    if (isMember) {
      this.ids?.add(id);
      return;
    }
    this.ids?.delete(id);
    this.arriving?.delete(id);
  }

  private settle(ids: Set<string>): void {
    this.gone.forEach((id) => ids.delete(id));
    this.ids = ids;
    this.arriving = null;
  }

  private async window(scope: SearchScope, window: AddedWindow, isCurrent: () => boolean): Promise<Set<string>> {
    const found = new Set<string>();
    await readPages({ api: this.api, scope, window }, (page) => {
      page.forEach((id) => found.add(id));
      return isCurrent();
    });
    return found;
  }

  private async pages(scope: SearchScope, window: AddedWindow, isCurrent: () => boolean): Promise<void> {
    await readPages({ api: this.api, scope, window }, (page) => {
      if (!isCurrent()) {
        return false;
      }
      page.forEach((id) => this.arriving?.add(id));
      this.onChange();
      return true;
    });
  }
}

// Where the job list's window stands in reading its order (ARCHITECTURE
// §9.2): the first page with its rows, then a page of ids at a time from the
// cursor the last one gave, one read at a time.

import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { ListParams } from "./listQuery";
import { type IdsPage, readFirst, readIds } from "./listRead";

export type Page = IdsPage & { jobs?: JobView[] };

/** Where a page of ids began: its index in the order and the cursor it was read from. */
export interface Checkpoint {
  index: number;
  cursor: string;
}

export class IdPages {
  private readonly api: EngineApi;
  /** Where the next page starts; `undefined` before the first, `null` after the last. */
  private cursor: string | null | undefined = undefined;
  private isReading = false;
  /** One for each page of ids after the first, in the order they were read. */
  private checkpoints: Checkpoint[] = [];

  constructor(api: EngineApi) {
    this.api = api;
  }

  /** Whether every page is in. */
  get isComplete(): boolean {
    return this.cursor === null;
  }

  /** Whether the first page has come. */
  get isStarted(): boolean {
    return this.cursor !== undefined;
  }

  /** Whether a page should be read now: none is under way and more are to come. */
  get canRead(): boolean {
    return !this.isReading && this.cursor !== null;
  }

  /** Nothing read: the next page is the first. */
  reset(): void {
    this.cursor = undefined;
    this.isReading = false;
    this.checkpoints = [];
  }

  /** The last page of ids that began at or before `index`. */
  checkpointAt(index: number): Checkpoint | undefined {
    const before = this.checkpoints.filter((checkpoint) => checkpoint.index <= index);
    return before[before.length - 1];
  }

  /** The next read starts again where `checkpoint`'s page began, and what was read from there is forgotten. */
  resume(checkpoint: Checkpoint): void {
    this.cursor = checkpoint.cursor;
    this.isReading = false;
    this.checkpoints = this.checkpoints.filter((each) => each.index < checkpoint.index);
  }

  /** Reads the next page; the first brings its rows and the count. */
  async read(params: ListParams): Promise<Page> {
    this.isReading = true;
    const cursor = this.cursor;
    return cursor === undefined ? await readFirst(this.api, params) : await readIds(this.api, params, cursor ?? undefined);
  }

  /** The page read answered, or failed: the next read starts after it, or where it did. `index` is where the page began in the order. */
  done(page: Page | null, index = 0): void {
    this.isReading = false;
    if (page === null) {
      return;
    }
    if (typeof this.cursor === "string") {
      this.checkpoints.push({ index, cursor: this.cursor });
    }
    this.cursor = page.next ?? null;
  }
}

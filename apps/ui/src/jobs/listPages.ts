// Where the job list's window stands in reading its order (ARCHITECTURE
// §9.2): the first page with its rows, then a page of ids at a time from the
// cursor the last one gave, one read at a time.

import type { JobView } from "../engine/rpc.gen";
import type { ListParams } from "./listQuery";
import { type IdsPage, type ListSource, readFirst, readIds } from "./listRead";

export type Page = IdsPage & { jobs?: JobView[] };

/**
 * Where a page of ids began: after the id that ended the page before it,
 * read from the cursor that page gave. An id, not an index, as rows placed
 * or kept above the page since move every index below them.
 */
export interface Checkpoint {
  after: string;
  cursor: string;
}

export class IdPages {
  private readonly source: ListSource;
  /** Where the next page starts; `undefined` before the first, `null` after the last. */
  private cursor: string | null | undefined = undefined;
  private isReading = false;
  /** One for each page of ids after the first, in the order they were read. */
  private checkpoints: Checkpoint[] = [];
  /** The last id of the latest page read, where the next page begins. */
  private lastId: string | undefined = undefined;

  constructor(source: ListSource) {
    this.source = source;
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
    this.lastId = undefined;
  }

  /**
   * The last page of ids that began at or before `index`, `indexOf` finding
   * where each began in the order now (-1 for nowhere); a page whose id
   * before it has left the order, or been moved, gives way to the one
   * before it.
   */
  checkpointAt(index: number, indexOf: (id: string) => number): Checkpoint | undefined {
    const before = this.checkpoints.filter((checkpoint) => {
      const at = indexOf(checkpoint.after);
      return at >= 0 && at < index;
    });
    return before[before.length - 1];
  }

  /** The next read starts again where `checkpoint`'s page began, and what was read from there is forgotten. */
  resume(checkpoint: Checkpoint): void {
    this.cursor = checkpoint.cursor;
    this.isReading = false;
    this.lastId = checkpoint.after;
    this.checkpoints = this.checkpoints.slice(0, Math.max(0, this.checkpoints.indexOf(checkpoint)));
  }

  /** Reads the next page; the first brings its rows and the count. */
  async read(params: ListParams): Promise<Page> {
    this.isReading = true;
    const cursor = this.cursor;
    return cursor === undefined ? await readFirst(this.source, params) : await readIds(this.source, params, cursor ?? undefined);
  }

  /** The page read answered, or failed: the next read starts after it, or where it did. */
  done(page: Page | null): void {
    this.isReading = false;
    if (page === null) {
      return;
    }
    if (typeof this.cursor === "string" && this.lastId !== undefined) {
      this.checkpoints.push({ after: this.lastId, cursor: this.cursor });
    }
    this.lastId = page.ids[page.ids.length - 1] ?? this.lastId;
    this.cursor = page.next ?? null;
  }
}

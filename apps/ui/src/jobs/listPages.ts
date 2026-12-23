// Where the job list's window stands in reading its order (ARCHITECTURE
// §9.2): the first page with its rows, then a page of ids at a time from the
// cursor the last one gave, one read at a time.

import type { JobView } from "../engine/rpc.gen";
import type { ListParams } from "./listQuery";
import { type IdsPage, type ListSource, readFirst, readIds } from "./listRead";

export type Page = IdsPage & { jobs?: JobView[] };

export class IdPages {
  private readonly source: ListSource;
  /** Where the next page starts; `undefined` before the first, `null` after the last. */
  private cursor: string | null | undefined = undefined;
  private isReading = false;

  constructor(source: ListSource) {
    this.source = source;
  }

  /** Whether every page is in. */
  get isComplete(): boolean {
    return this.cursor === null;
  }

  /** Where the next page of ids begins; `undefined` before the first page and after the last. */
  get nextCursor(): string | undefined {
    return typeof this.cursor === "string" ? this.cursor : undefined;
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
    this.cursor = page.next ?? null;
  }
}

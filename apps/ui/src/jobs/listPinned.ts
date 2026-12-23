// Selected jobs a new filter hides: the list reads them again by id, and
// those it no longer matches stay on screen at the top, marked (FEATURES §5
// "Sorting and order"), so nothing selected is acted on unseen.

import type { EngineApi } from "../engine/rpc.gen";
import type { ListParams } from "./listQuery";
import { PAGE, readOrder } from "./listRead";
import type { WindowRows } from "./listRows";

/**
 * Checks the selected jobs the order read does not have, a page of ids a
 * read; those that match are left to their pages. `isCurrent` says whether
 * the answers are still wanted. Returns whether any stayed, marked.
 */
export async function placePinned(api: EngineApi, held: WindowRows, read: { params: ListParams; isCurrent: () => boolean }): Promise<boolean> {
  const missing = held.pinnedIds().filter((id) => !held.isRead(id));
  const outside: string[] = [];
  for (let start = 0; start < missing.length; start += PAGE) {
    const named = missing.slice(start, start + PAGE);
    const matched = new Set(await readOrder(api, read.params, named));
    if (!read.isCurrent()) {
      return false;
    }
    outside.push(...named.filter((id) => !matched.has(id)));
  }
  held.keepOutside(outside);
  return outside.length > 0;
}

interface PinCheckDeps {
  api: EngineApi;
  held: WindowRows;
  /** Selected jobs stayed on screen, marked. */
  onMarked: () => void;
  /** The check failed for the read still current. */
  onFailed: (error: unknown) => void;
}

/** The check of the selected jobs a read from the top lacks, once its first page is in: one for each read. */
export class PinCheck {
  private readonly deps: PinCheckDeps;
  /** The read from the top whose first page is to check. */
  private due: number | null = null;

  constructor(deps: PinCheckDeps) {
    this.deps = deps;
  }

  /** The read from the top `generation` began. */
  begin(generation: number): void {
    this.due = generation;
  }

  /** The first page of the read `generation` is in; `isCurrent` says whether that read still is. */
  run(generation: number, params: ListParams | null, isCurrent: () => boolean): void {
    if (this.due !== generation || params === null) {
      return;
    }
    this.due = null;
    placePinned(this.deps.api, this.deps.held, { params, isCurrent }).then(
      (isMarked) => isMarked && this.deps.onMarked(),
      (error: unknown) => isCurrent() && this.deps.onFailed(error),
    );
  }
}

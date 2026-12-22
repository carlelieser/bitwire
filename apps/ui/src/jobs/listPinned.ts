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

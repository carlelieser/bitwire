// Reading the engine's answer to a query and its filters, a page at a time (ARCHITECTURE §9.2).

import type { EngineApi, JobListParams } from "../engine/rpc.gen";
import type { FilterParams } from "./filters";
import type { SearchScope } from "./searchState";

const PAGE = 1000;

/** The jobs added within it, in Unix seconds: `addedSince` is included, `addedBefore` is not. */
export interface AddedWindow {
  addedSince?: number;
  addedBefore?: number;
}

export interface PageRequest {
  api: EngineApi;
  scope: SearchScope;
  window: AddedWindow;
}

/** Where the window and the date filter overlap; `undefined` when no job can be in both. */
export function narrowed(filters: FilterParams, window: AddedWindow): AddedWindow | undefined {
  const since = Math.max(filters.addedSince ?? Number.NEGATIVE_INFINITY, window.addedSince ?? Number.NEGATIVE_INFINITY);
  const before = Math.min(filters.addedBefore ?? Number.POSITIVE_INFINITY, window.addedBefore ?? Number.POSITIVE_INFINITY);
  if (since >= before) {
    return undefined;
  }
  return { ...(Number.isFinite(since) ? { addedSince: since } : {}), ...(Number.isFinite(before) ? { addedBefore: before } : {}) };
}

function paramsOf(request: PageRequest, window: AddedWindow, cursor: string | undefined): JobListParams {
  const { query, filters } = request.scope;
  const params: JobListParams = { ...(query === "" ? {} : { query }), limit: PAGE, ...filters, ...window };
  return cursor === undefined ? params : { ...params, cursor };
}

/**
 * Reads the answer page by page, handing each page's ids to `onPage`, which
 * answers whether to go on: `false` stops at that page boundary. A window
 * that holds no job the date filter allows reads nothing.
 */
export async function readPages(request: PageRequest, onPage: (ids: readonly string[]) => boolean): Promise<void> {
  const window = narrowed(request.scope.filters, request.window);
  let cursor: string | undefined;
  while (window !== undefined) {
    const page = await request.api.jobList(paramsOf(request, window, cursor));
    cursor = page.nextCursor;
    if (!onPage(page.jobs.map((job) => job.id)) || cursor === undefined) {
      return;
    }
  }
}

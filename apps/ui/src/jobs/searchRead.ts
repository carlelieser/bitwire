// Reading the engine's answer to a query, a page at a time (ARCHITECTURE §9.2).

import type { EngineApi, JobListParams } from "../engine/rpc.gen";

const PAGE = 1000;

/** The jobs added within it, in Unix seconds: `addedSince` is included, `addedBefore` is not. */
export interface AddedWindow {
  addedSince?: number;
  addedBefore?: number;
}

export interface PageRequest {
  api: EngineApi;
  query: string;
  window: AddedWindow;
}

function paramsOf(request: PageRequest, cursor: string | undefined): JobListParams {
  const params: JobListParams = { query: request.query, limit: PAGE, ...request.window };
  return cursor === undefined ? params : { ...params, cursor };
}

/**
 * Reads the answer page by page, handing each page's ids to `onPage`, which
 * answers whether to go on: `false` stops at that page boundary.
 */
export async function readPages(request: PageRequest, onPage: (ids: readonly string[]) => boolean): Promise<void> {
  let cursor: string | undefined;
  do {
    const page = await request.api.jobList(paramsOf(request, cursor));
    if (!onPage(page.jobs.map((job) => job.id))) {
      return;
    }
    cursor = page.nextCursor;
  } while (cursor !== undefined);
}

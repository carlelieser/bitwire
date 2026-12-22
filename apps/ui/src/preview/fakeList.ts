// The fake engine's `job.list` pages: the jobs its query and filters keep,
// from its cursor on.

import type { JobListParams, JobView, ListResult } from "../engine/rpc.gen";
import { isListed, queryWords } from "./fakeSearch";

const PAGE = 1000;

export function listPage(all: readonly JobView[], params: JobListParams): ListResult {
  const wanted = queryWords(params);
  const matching = all.filter((entry) => isListed(entry, params, wanted));
  const from = params.cursor === undefined ? 0 : matching.findIndex((entry) => entry.id === params.cursor) + 1;
  const page = matching.slice(from, from + (params.limit ?? PAGE));
  const last = page.at(-1);
  return last !== undefined && from + page.length < matching.length ? { jobs: page, nextCursor: last.id } : { jobs: page };
}

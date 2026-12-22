// The fake engine's `job.list` pages: the jobs its query and filters keep,
// in its order, from its cursor on, with their total on the first page.

import type { JobListParams, JobView, ListResult } from "../engine/rpc.gen";
import { isListed, queryWords } from "./fakeSearch";
import { afterCursor, cursorOf, sortJobs } from "./fakeSort";

const PAGE = 1000;

export function listPage(all: readonly JobView[], params: JobListParams): ListResult {
  const wanted = queryWords(params);
  const matching = sortJobs(all.filter((entry) => isListed(entry, params, wanted)), params.sort);
  const rest = params.cursor === undefined ? matching : afterCursor(matching, params.cursor, params.sort);
  const page = rest.slice(0, params.limit ?? PAGE);
  const last = page.at(-1);
  const total = params.cursor === undefined ? { total: matching.length } : {};
  const next = last !== undefined && page.length < rest.length ? { nextCursor: cursorOf(last, params.sort) } : {};
  return { jobs: page, ...next, ...total };
}

// The fake engine's `history.countExpired`: the finished downloads a
// `history.retention` value would remove, counted as the engine counts them,
// newest first by completion for a count and by age for days. The fake's
// clock is always believed, so it never answers `pending`.

import type { CountExpiredResult, JobView } from "../engine/rpc.gen";
import { refused } from "./refusals";

const DAY = 86_400;

const NOT_A_RETENTION =
  'history.retention must be "forever", a number of days such as "30d", or a number of downloads such as "500 items"';

/** What `retention` would remove from `jobs` at `now`, Unix seconds. */
export function countExpired(jobs: readonly JobView[], retention: string, now: number): CountExpiredResult {
  const completed = jobs.flatMap((job) => (job.state === "complete" && job.completedAt !== undefined ? [job.completedAt] : []));
  const text = retention.trim().toLowerCase();
  if (text === "forever") {
    return { count: 0 };
  }
  const days = /^(\d+)d$/.exec(text)?.[1];
  if (days !== undefined) {
    return { count: completed.filter((at) => at < now - Number(days) * DAY).length };
  }
  const items = /^(\d+) items?$/.exec(text)?.[1];
  if (items !== undefined) {
    return { count: Math.max(0, completed.length - Number(items)) };
  }
  throw refused({ kind: "invalid_input", field: "history.retention", rule: { name: "notARetention" } }, NOT_A_RETENTION);
}

// The order the job list shows its rows in (FEATURES §5 "Job list"): a row,
// the sorts, and how each compares.

import type { JobView } from "../engine/rpc.gen";
import { checksumStatusRank, listChecksumStatus } from "./checksumStatus";
import { percent, secondsLeft, viewState } from "./format";

export interface Row {
  job: JobView;
  /** Bytes per second from the latest progress event; 0 when idle. */
  speed: number;
  /** Open connections from the latest progress event; 0 when idle. */
  connections: number;
  /** Bytes hashed so far, from the latest progress event while the job verifies. */
  verifiedBytes?: number;
  /** Counts the job's added, updated, and state events; progress events leave it, so a change to what is saved shows. */
  revision: number;
}

export type SortKey = "name" | "size" | "progress" | "speed" | "eta" | "state" | "added" | "connections" | "checksum";
export type Direction = "ascending" | "descending";

export interface Sort {
  key: SortKey;
  direction: Direction;
}

/** Live values order rows once, when the sort is chosen; later changes move nothing. */
export const LIVE_KEYS: ReadonlySet<SortKey> = new Set(["progress", "speed", "eta", "connections"]);

type Compare = (left: Row, right: Row) => number;

export const byAdded: Compare = (left, right) =>
  left.job.createdAt - right.job.createdAt || (left.job.id < right.job.id ? -1 : left.job.id > right.job.id ? 1 : 0);

/** A queue's own order: queue position, lowest first. */
export const byPosition: Compare = (left, right) =>
  (left.job.position ?? Number.POSITIVE_INFINITY) - (right.job.position ?? Number.POSITIVE_INFINITY) || byAdded(left, right);

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** Missing values sort last whichever the direction. */
const KEYS: Record<SortKey, (row: Row) => number | string | undefined> = {
  name: (row) => row.job.name,
  size: (row) => row.job.totalBytes,
  progress: (row) => percent(row.job),
  speed: (row) => row.speed,
  eta: (row) => secondsLeft(row.job, row.speed),
  state: (row) => viewState(row.job.state),
  added: (row) => row.job.createdAt,
  connections: (row) => row.connections,
  checksum: (row) => checksumStatusRank(listChecksumStatus(row.job.checksums)),
};

export function comparer(sort: Sort): Compare {
  const key = KEYS[sort.key];
  const sign = sort.direction === "ascending" ? 1 : -1;
  return (left, right) => {
    const [a, b] = [key(left), key(right)];
    if (a === undefined || b === undefined) {
      return a === b ? byAdded(right, left) : a === undefined ? 1 : -1;
    }
    const order = typeof a === "string" ? collator.compare(a, String(b)) : a - (b as number);
    return sign * order || byAdded(right, left);
  };
}

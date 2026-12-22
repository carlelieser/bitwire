// A job list row, and the sorts a person can choose (FEATURES §5 "Job list").

import type { JobView } from "../engine/rpc.gen";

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

/** Values only the window holds: it orders the rows it has read by them, once, when the sort is chosen. */
export const LIVE_KEYS: ReadonlySet<SortKey> = new Set(["progress", "speed", "eta", "connections"]);

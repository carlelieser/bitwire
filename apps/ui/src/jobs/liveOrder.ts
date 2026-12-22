// How a sort by a live value orders the rows the window holds (FEATURES §5
// "Sorting and order"): once, by the values they show then.

import { percent, secondsLeft } from "./format";
import type { Row, Sort, SortKey } from "./tableOrder";

type LiveKey = Extract<SortKey, "progress" | "speed" | "eta" | "connections">;

/** Missing values sort last whichever the direction. */
const KEYS: Record<LiveKey, (row: Row) => number | undefined> = {
  progress: (row) => percent(row.job),
  speed: (row) => row.speed,
  eta: (row) => secondsLeft(row.job, row.speed),
  connections: (row) => row.connections,
};

function compare(sort: Sort): (left: Row, right: Row) => number {
  const key = KEYS[sort.key as LiveKey];
  const sign = sort.direction === "ascending" ? 1 : -1;
  return (left, right) => {
    const [a, b] = [key(left), key(right)];
    if (a === undefined || b === undefined) {
      return a === b ? 0 : a === undefined ? 1 : -1;
    }
    return sign * (a - b);
  };
}

/** `order` with the rows held sorted by `sort`, in a stable sort, and the ids without a row after them as they were. */
export function liveOrder(order: readonly string[], rowOf: (id: string) => Row | undefined, sort: Sort): string[] {
  const held = order.flatMap((id) => rowOf(id) ?? []);
  const sorted = held.sort(compare(sort)).map((row) => row.job.id);
  const isHeld = new Set(sorted);
  return [...sorted, ...order.filter((id) => !isHeld.has(id))];
}

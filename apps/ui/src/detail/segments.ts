// The segment map's cells (DESIGN §4.4): equal byte slices of the file, each
// complete, in flight, or missing.

import type { ConnectionView, SegmentsView } from "../engine/rpc.gen";

export type CellStatus = "done" | "active" | "missing";

const CELL = 6;
const GAP = 1;
const MAX_ROWS = 8;

const countFormat = new Intl.NumberFormat();

/** Cells that fill `width` pixels in whole rows. */
export function cellCapacity(width: number): number {
  return Math.max(0, Math.floor((width + GAP) / (CELL + GAP))) * MAX_ROWS;
}

/** `[start, end)` of cell `index` when `size` bytes fill `count` cells. */
export function cellRange(index: number, count: number, size: number): [number, number] {
  return [Math.floor((index * size) / count), Math.floor(((index + 1) * size) / count)];
}

/**
 * The next byte a connection writes. Its range is sampled less often than the
 * written bytes, so it may start inside what is already complete.
 */
function heads(segments: SegmentsView, connections: readonly ConnectionView[]): number[] {
  return connections.flatMap(({ remaining: [start = 0, end = 0] }) => {
    const written = segments.complete.find(([from = 0, to = 0]) => from <= start && start < to);
    const head = written?.[1] ?? start;
    return head < end ? [head] : [];
  });
}

/** A cell is complete once every byte is written, and in flight while a connection writes into it. */
export function cells(segments: SegmentsView, connections: readonly ConnectionView[], capacity: number): CellStatus[] {
  const size = segments.size ?? 0;
  const count = Math.min(capacity, size);
  const writing = heads(segments, connections);
  let next = 0;
  return Array.from({ length: count }, (_, index) => {
    const [start, end] = cellRange(index, count, size);
    while (next < segments.complete.length && (segments.complete[next]?.[1] ?? 0) <= start) {
      next += 1;
    }
    const [from, to] = segments.complete[next] ?? [];
    if (from !== undefined && to !== undefined && from <= start && to >= end) {
      return "done";
    }
    return writing.some((head) => head >= start && head < end) ? "active" : "missing";
  });
}

/** What a screen reader hears for the whole map. */
export function summary(all: readonly CellStatus[]): string {
  const count = (status: CellStatus) => all.filter((cell) => cell === status).length;
  const blocks = `${countFormat.format(count("done"))} of ${countFormat.format(all.length)} blocks complete`;
  const active = count("active");
  return active === 0 ? blocks : `${blocks}, ${countFormat.format(active)} in progress`;
}

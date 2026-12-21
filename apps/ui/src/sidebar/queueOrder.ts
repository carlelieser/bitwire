// Where a queue goes when it is dragged or moved by key among the user
// queues; the default queue stays first (FEATURES §5 "Sidebar").

import type { QueueMoveParams } from "../engine/rpc.gen";

/**
 * The move that puts `id` at `slot`, a gap between the user queues `ids`
 * from 0 (first) to `ids.length` (last); `undefined` when it stays put.
 */
export function dropMove(ids: readonly string[], id: string, slot: number): QueueMoveParams | undefined {
  const from = ids.indexOf(id);
  const isInPlace = slot === from || slot === from + 1;
  if (from < 0 || isInPlace || slot < 0 || slot > ids.length) {
    return undefined;
  }
  const target = ids[slot];
  return target === undefined ? { id, to: "bottom" } : { id, before: target };
}

/** One place up (-1) or down (1); `undefined` at the edge. */
export function stepMove(ids: readonly string[], id: string, step: -1 | 1): QueueMoveParams | undefined {
  const from = ids.indexOf(id);
  return from < 0 ? undefined : dropMove(ids, id, step < 0 ? from - 1 : from + 2);
}

/** The gap the pointer is over: how many item middles lie above it. */
export function slotAt(middles: readonly number[], pointerY: number): number {
  return middles.filter((middle) => middle < pointerY).length;
}


import type { QueueMoveParams } from "../engine/rpc.gen";

/** `slot` is a gap between the user queues `ids`: 0 first, `ids.length` last. */
export function dropMove(ids: readonly string[], id: string, slot: number): QueueMoveParams | undefined {
  const from = ids.indexOf(id);
  const isInPlace = slot === from || slot === from + 1;
  if (from < 0 || isInPlace || slot < 0 || slot > ids.length) {
    return undefined;
  }
  const target = ids[slot];
  return target === undefined ? { id, to: "bottom" } : { id, before: target };
}

export function stepMove(ids: readonly string[], id: string, step: -1 | 1): QueueMoveParams | undefined {
  const from = ids.indexOf(id);
  return from < 0 ? undefined : dropMove(ids, id, step < 0 ? from - 1 : from + 2);
}

export function slotAt(middles: readonly number[], pointerY: number): number {
  return middles.filter((middle) => middle < pointerY).length;
}


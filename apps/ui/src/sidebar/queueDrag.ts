// Dragging a queue in the sidebar to a new place among the user queues.

import { createSignal } from "solid-js";

import type { QueueMoveParams } from "../engine/rpc.gen";
import { DRAG_THRESHOLD, trackPointer } from "../jobs/columnPointer";
import { dropMove, slotAt } from "./queueOrder";

/** The vertical middle of each item, in `ids` order. */
function middles(list: HTMLElement, ids: readonly string[]): number[] {
  return ids.map((id) => {
    const box = list.querySelector(`[data-queue-id="${CSS.escape(id)}"]`)?.getBoundingClientRect();
    return box === undefined ? Number.POSITIVE_INFINITY : box.top + box.height / 2;
  });
}

/** `ids` are the user queues in order; a drag ends in `onMove` only when the queue changes place. */
export function createQueueDrag(ids: () => readonly string[], onMove: (params: QueueMoveParams) => void) {
  const [dragging, setDragging] = createSignal<string | null>(null);
  const [slot, setSlot] = createSignal<number | null>(null);
  let hasMoved = false;
  const settle = () => {
    setDragging(null);
    setSlot(null);
  };
  const begin = (event: PointerEvent, id: string) => {
    if (event.button !== 0 || !ids().includes(id)) {
      return;
    }
    const list = (event.currentTarget as HTMLElement).closest("ul") as HTMLElement;
    const originY = event.clientY;
    hasMoved = false;
    trackPointer(event, {
      onMove: (move) => {
        hasMoved = hasMoved || Math.abs(move.clientY - originY) > DRAG_THRESHOLD;
        setDragging(hasMoved ? id : null);
        setSlot(hasMoved ? slotAt(middles(list, ids()), move.clientY) : null);
      },
      onEnd: (end) => {
        const params = hasMoved ? dropMove(ids(), id, slotAt(middles(list, ids()), end.clientY)) : undefined;
        settle();
        if (params !== undefined) {
          onMove(params);
        }
      },
      onCancel: settle,
    });
  };
  /** True once after a drag, so the click that ends it does not open the view. */
  const wasDragged = () => {
    const was = hasMoved;
    hasMoved = false;
    return was;
  };
  /** Which edge of the item `id` the drop line is on, while a drag would move the queue there. */
  const dropEdge = (id: string): "before" | "after" | undefined => {
    const [at, dragged, list] = [slot(), dragging(), ids()];
    if (at === null || dragged === null || dropMove(list, dragged, at) === undefined) {
      return undefined;
    }
    if (list[at] === id) {
      return "before";
    }
    return at === list.length && list.at(-1) === id ? "after" : undefined;
  };
  return { begin, wasDragged, dragging, dropEdge };
}

export type QueueDrag = ReturnType<typeof createQueueDrag>;

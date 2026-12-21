// Dragging a column title across the header to a new place.

import { createSignal } from "solid-js";

import type { ColumnState } from "./columnState";
import { columnAt, DRAG_THRESHOLD, trackPointer } from "./columnPointer";
import type { ColumnKey } from "./columns";

export interface Drop {
  key: ColumnKey;
  side: "before" | "after";
}

/** The header cell the dragged column would land on, and which side of it. */
function dropFor(columns: ColumnState, dragged: ColumnKey, target: ColumnKey | undefined): Drop | null {
  if (target === undefined || target === dragged) {
    return null;
  }
  const keys = columns.keys();
  return { key: target, side: keys.indexOf(target) > keys.indexOf(dragged) ? "after" : "before" };
}

export function createReorder(columns: ColumnState) {
  const [drop, setDrop] = createSignal<Drop | null>(null);
  const [dragging, setDragging] = createSignal<ColumnKey | null>(null);
  let hasMoved = false;
  const settle = () => {
    setDrop(null);
    setDragging(null);
  };
  const begin = (event: PointerEvent, key: ColumnKey) => {
    const header = (event.currentTarget as HTMLElement).closest<HTMLElement>(".job-header") as HTMLElement;
    const originX = event.clientX;
    hasMoved = false;
    trackPointer(event, {
      onMove: (move) => {
        hasMoved = hasMoved || Math.abs(move.clientX - originX) > DRAG_THRESHOLD;
        setDragging(hasMoved ? key : null);
        setDrop(hasMoved ? dropFor(columns, key, columnAt(header, move.clientX)) : null);
      },
      onEnd: (end) => {
        const target = hasMoved ? columnAt(header, end.clientX) : undefined;
        settle();
        if (target !== undefined) {
          columns.move(key, target);
          header.querySelector<HTMLElement>(`[data-column="${key}"] button`)?.focus();
        }
      },
      onCancel: settle,
    });
  };
  /** True once after a drag, so the click that ends it does not sort. */
  const wasDragged = () => {
    const was = hasMoved;
    hasMoved = false;
    return was;
  };
  return { drop, dragging, begin, wasDragged };
}

export type Reorder = ReturnType<typeof createReorder>;

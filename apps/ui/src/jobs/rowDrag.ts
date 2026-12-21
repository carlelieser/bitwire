// Dragging rows by their handle to a new place in a queue view. The drop
// point comes from the pointer's offset and the row height, not from row
// elements, so it holds for rows the virtualized list has not drawn.

import { createSignal } from "solid-js";

import type { JobMoveParams } from "../engine/rpc.gen";
import { DRAG_THRESHOLD, trackPointer } from "./columnPointer";
import { draggedIds, dropMove, slotAt } from "./rowOrder";

/** What the list needs to let rows be moved: whether they can be now, and how. */
export interface RowMoves {
  isAllowed: () => boolean;
  move: (params: JobMoveParams) => void;
}

export interface RowDragSource {
  /** The rows in list order. */
  ids: () => readonly string[];
  selected: () => ReadonlySet<string>;
  rowHeight: () => number;
  onMove: (params: JobMoveParams) => void;
}

/** Scrolls the list while the pointer is within a row of its top or bottom edge. */
function scrollNearEdge(viewport: HTMLElement, pointerY: number, rowHeight: number) {
  const box = viewport.getBoundingClientRect();
  if (pointerY < box.top + rowHeight) {
    viewport.scrollTop -= rowHeight / 2;
  } else if (pointerY > box.bottom - rowHeight) {
    viewport.scrollTop += rowHeight / 2;
  }
}

interface DragState {
  setSlot: (slot: number | null) => void;
  setMoving: (ids: readonly string[]) => void;
}

/** The press on a row's handle, and the box every row is placed in. */
interface DragStart {
  event: PointerEvent;
  id: string;
  rows: HTMLElement;
}

function follow(source: RowDragSource, state: DragState, start: DragStart) {
  const { event, id, rows } = start;
  const dragged = draggedIds(source.ids(), source.selected(), id);
  const slotFor = (pointerY: number) => slotAt(pointerY - rows.getBoundingClientRect().top, source.rowHeight(), source.ids().length);
  const settle = () => {
    state.setSlot(null);
    state.setMoving([]);
  };
  let hasMoved = false;
  trackPointer(event, {
    onMove: (move) => {
      hasMoved = hasMoved || Math.abs(move.clientY - event.clientY) > DRAG_THRESHOLD;
      if (hasMoved) {
        state.setMoving(dragged);
        state.setSlot(slotFor(move.clientY));
        scrollNearEdge(rows.parentElement ?? rows, move.clientY, source.rowHeight());
      }
    },
    onEnd: (end) => {
      const params = hasMoved ? dropMove(source.ids(), dragged, slotFor(end.clientY)) : undefined;
      settle();
      if (params !== undefined) {
        source.onMove(params);
      }
    },
    onCancel: settle,
  });
}

export function createRowDrag(source: RowDragSource) {
  const [slot, setSlot] = createSignal<number | null>(null);
  const [moving, setMoving] = createSignal<readonly string[]>([]);
  /** `rows` is the box every row is placed in. */
  const begin = (event: PointerEvent, id: string, rows: HTMLElement) => {
    if (event.button === 0) {
      event.preventDefault();
      follow(source, { setSlot, setMoving }, { event, id, rows });
    }
  };
  /** The gap the drop line is drawn at, while dropping there would move something. */
  const line = () => {
    const at = slot();
    return at === null || dropMove(source.ids(), moving(), at) === undefined ? null : at;
  };
  return { begin, line, moving };
}

export type RowDrag = ReturnType<typeof createRowDrag>;

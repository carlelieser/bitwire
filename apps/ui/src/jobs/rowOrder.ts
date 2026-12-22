// Where rows go when they are dragged or moved by key in a queue view
// (FEATURES §5 "Sorting and order"): only in the queue's own order, and
// only while the engine is connected and no search narrows the list.

import type { JobMoveParams } from "../engine/rpc.gen";
import type { View } from "../sidebar/views";
import type { Sort } from "./table";

export interface ReorderInput {
  view: View;
  sort: Sort | null;
  isDimmed: boolean;
  isSearching: boolean;
}

export function canReorder(input: ReorderInput): boolean {
  const isOrdered = input.view.kind === "queue" && input.sort === null;
  return isOrdered && !input.isDimmed && !input.isSearching;
}

/** The ids of `selected` in list order, or `id` alone when it is not selected. */
export function draggedIds(ids: readonly string[], selected: ReadonlySet<string>, id: string): string[] {
  return selected.has(id) ? ids.filter((each) => selected.has(each)) : [id];
}

/**
 * The move that puts `moving` together at `slot`, a gap between the rows
 * `ids` from 0 (first) to `ids.length` (last); `undefined` when no row
 * would change place.
 */
export function dropMove(ids: readonly string[], moving: readonly string[], slot: number): JobMoveParams | undefined {
  const chosen = new Set(moving);
  const before = ids.slice(Math.max(0, slot)).find((id) => !chosen.has(id));
  const rest = ids.filter((id) => !chosen.has(id));
  const at = before === undefined ? rest.length : rest.indexOf(before);
  const next = [...rest.slice(0, at), ...ids.filter((id) => chosen.has(id)), ...rest.slice(at)];
  const isSame = next.every((id, index) => id === ids[index]);
  if (moving.length === 0 || isSame) {
    return undefined;
  }
  return before === undefined ? { ids: [...moving], to: "bottom" } : { ids: [...moving], before };
}

/** The selected rows one place up (-1) or down (1); `undefined` at the edge. */
export function stepMove(ids: readonly string[], selected: ReadonlySet<string>, step: -1 | 1): JobMoveParams | undefined {
  const moving = ids.filter((id) => selected.has(id));
  const first = ids.indexOf(moving[0] ?? "");
  const last = ids.indexOf(moving.at(-1) ?? "");
  if (first < 0) {
    return undefined;
  }
  return dropMove(ids, moving, step < 0 ? first - 1 : last + 2);
}

/** The gap under the pointer, from its offset in the rows' box; rows are `rowHeight` tall. */
export function slotAt(offsetY: number, rowHeight: number, count: number): number {
  return Math.min(count, Math.max(0, Math.round(offsetY / rowHeight)));
}

export type ReorderKey = -1 | 1;

/** Alt+↑ and Alt+↓ move the selection; `undefined` for any other key. */
export function reorderKey(input: Pick<KeyboardEvent, "key" | "altKey" | "shiftKey" | "metaKey" | "ctrlKey">): ReorderKey | undefined {
  const hasOtherModifier = input.shiftKey || input.metaKey || input.ctrlKey;
  if (!input.altKey || hasOtherModifier) {
    return undefined;
  }
  return ({ ArrowUp: -1, ArrowDown: 1 } as const)[input.key as "ArrowUp" | "ArrowDown"];
}

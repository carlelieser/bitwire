// The list's column layout as the window uses it: kept per view in storage,
// with its columns shown, hidden, or reset, fitted to the room the list has,
// and previewed while a column is dragged.

import { type Accessor, createComputed, createMemo, createSignal, on } from "solid-js";

import {
  type ColumnKey,
  type ColumnLayout,
  defaultLayout,
  fitColumns,
  moveColumn,
  parseLayout,
  resizeColumn,
  serializeLayout,
  toggleColumn,
  trackTemplate,
} from "./columns";

const KEY_PREFIX = "job-columns:";

function sameKeys(left: readonly ColumnKey[], right: readonly ColumnKey[]): boolean {
  return left.length === right.length && left.every((key, index) => key === right[index]);
}

/** `view` names the sidebar view (`viewKey`); each keeps its own layout, read again when the view changes. */
export function createColumnState(storage: Pick<Storage, "getItem" | "setItem">, view: Accessor<string>) {
  const storageKey = () => KEY_PREFIX + view();
  const read = () => parseLayout(storage.getItem(storageKey())) ?? defaultLayout();
  const [stored, setStored] = createSignal<ColumnLayout>(read());
  const [draft, setDraft] = createSignal<ColumnLayout | null>(null);
  createComputed(
    on(view, () => {
      setDraft(null);
      setStored(read());
    }, { defer: true }),
  );
  const [available, setAvailable] = createSignal(Number.POSITIVE_INFINITY);
  const fitted = createMemo(() => fitColumns(stored(), available()));
  /** Rows render from these; they change only when a column appears, goes, or moves. */
  const keys = createMemo(() => fitted().map((column) => column.key), [], { equals: sameKeys });
  const template = createMemo(() => trackTemplate(draft() ?? fitted()));
  const commit = (next: ColumnLayout) => {
    setDraft(null);
    setStored(next);
    storage.setItem(storageKey(), serializeLayout(next));
  };
  return {
    keys,
    template,
    setAvailable,
    widthOf: (key: ColumnKey) => fitted().find((column) => column.key === key)?.width ?? 0,
    preview: (key: ColumnKey, width: number) => setDraft(resizeColumn(fitted(), key, width)),
    resize: (key: ColumnKey, width: number) => commit(resizeColumn(stored(), key, width)),
    cancel: () => setDraft(null),
    move: (key: ColumnKey, target: ColumnKey) => commit(moveColumn(stored(), key, target)),
    /** Every column, shown or hidden, in layout order. */
    layout: stored,
    toggle: (key: ColumnKey) => commit(toggleColumn(stored(), key)),
    reset: () => commit(defaultLayout()),
  };
}

export type ColumnState = ReturnType<typeof createColumnState>;

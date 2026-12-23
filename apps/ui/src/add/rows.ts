// The add dialog's rows, each in a signal of its own keyed by its input, and
// their order in another: a change to one row reaches what reads that row and
// nothing else, so a probe answer for one of 10,000 rows costs one row's work.

import { type Accessor, batch, createSignal, type Setter, untrack } from "solid-js";

import type { Entry } from "./model";

type Cell = [read: Accessor<Entry | undefined>, write: Setter<Entry | undefined>];

export interface RowStore {
  /** The rows' inputs, in the list's order. */
  order: Accessor<readonly string[]>;
  /** One row, tracked alone; none for an input not in the list. */
  row: (input: string) => Entry | undefined;
  /** Every row, in order; reading it tracks every row. */
  entries: () => Entry[];
  /** The first rows that `isWanted` keeps, up to `limit`; tracks only the rows it reads. */
  first: (isWanted: (entry: Entry) => boolean, limit: number) => Entry[];
  update: (input: string, change: (entry: Entry) => Entry) => void;
  /** Applies `change` to every row; a row it returns unchanged notifies nothing. */
  updateAll: (change: (entry: Entry) => Entry) => void;
  /** The list becomes `inputs`, in that order: a row kept keeps its state, a new one starts as `make` gives it. */
  replace: (inputs: readonly string[], make: (input: string) => Entry) => void;
}

/** What reads the rows without changing them. */
export type RowReader = Pick<RowStore, "order" | "row">;

/** Makes the cells say `inputs`: a cell kept keeps its row, one that goes says none, a new one starts as `make` gives it. */
function reconcile(cells: Map<string, Cell>, inputs: readonly string[], make: (input: string) => Entry) {
  const kept = new Set(inputs);
  for (const [input, cell] of [...cells].filter(([input]) => !kept.has(input))) {
    cells.delete(input);
    cell[1](undefined);
  }
  inputs.filter((input) => !cells.has(input)).forEach((input) => cells.set(input, createSignal<Entry | undefined>(make(input))));
}

export function createRowStore(): RowStore {
  const cells = new Map<string, Cell>();
  const [order, setOrder] = createSignal<readonly string[]>([]);
  const row = (input: string) => {
    const cell = cells.get(input);
    if (cell === undefined) {
      order();
      return undefined;
    }
    return cell[0]();
  };
  const update = (input: string, change: (entry: Entry) => Entry) => {
    const cell = cells.get(input);
    const entry = cell === undefined ? undefined : untrack(cell[0]);
    if (cell !== undefined && entry !== undefined) {
      cell[1](change(entry));
    }
  };
  const replace = (inputs: readonly string[], make: (input: string) => Entry) =>
    batch(() => {
      reconcile(cells, inputs, make);
      setOrder(inputs);
    });
  const entries = () => order().flatMap((input) => row(input) ?? []);
  const first = (isWanted: (entry: Entry) => boolean, limit: number) => {
    const found: Entry[] = [];
    for (const input of order()) {
      if (found.length >= limit) {
        break;
      }
      const entry = row(input);
      if (entry !== undefined && isWanted(entry)) {
        found.push(entry);
      }
    }
    return found;
  };
  const updateAll = (change: (entry: Entry) => Entry) => batch(() => untrack(order).forEach((input) => update(input, change)));
  return { order, row, entries, first, update, updateAll, replace };
}

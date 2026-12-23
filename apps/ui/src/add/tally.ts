// Sums over the add dialog's rows kept as they change: each row's share is
// worked out when that row changes, and the sum moves by the difference, so
// what the whole list adds up to (rows to add, rows that block Download, bytes
// to fetch, category folders) costs one row's work per change, not the list's.

import { batch, createComputed, createRoot, createSignal, getOwner, on, onCleanup, untrack } from "solid-js";

import type { Entry } from "./model";
import type { RowReader } from "./rows";

/** What one row adds to each sum, by key. */
export type Contribution = Readonly<Record<string, number>>;

/** Sums by key; a key no row adds to is 0. */
export interface Sums {
  amount: (key: string) => number;
  /** The keys that start with `prefix` and sum to more than 0, in the order they first came. */
  keys: (prefix: string) => string[];
}

/** The sums of `contributions`. */
export function sumOf(contributions: Iterable<Contribution>): Sums {
  const sums = new Map<string, number>();
  for (const contribution of contributions) {
    Object.entries(contribution).forEach(([key, amount]) => sums.set(key, (sums.get(key) ?? 0) + amount));
  }
  return readerOf(sums);
}

function readerOf(sums: ReadonlyMap<string, number>): Sums {
  return {
    amount: (key) => sums.get(key) ?? 0,
    keys: (prefix) => [...sums].filter(([key, amount]) => key.startsWith(prefix) && amount > 0).map(([key]) => key),
  };
}

export interface Tally extends Sums {
  /** A new value whenever any row's share of `key` changes, as when a row is checked or unchecked. */
  changes: (key: string) => number;
}

/** Sums that move by the difference between a row's share before and after, counting each key's changes. */
function createMovingSums() {
  const sums = new Map<string, number>();
  const changed = new Map<string, number>();
  const [version, setVersion] = createSignal(0);
  const move = (before: Contribution, after: Contribution) => {
    const keys = new Set([...Object.keys(before), ...Object.keys(after)]);
    const moved = [...keys].filter((key) => (before[key] ?? 0) !== (after[key] ?? 0));
    moved.forEach((key) => {
      sums.set(key, (sums.get(key) ?? 0) - (before[key] ?? 0) + (after[key] ?? 0));
      changed.set(key, (changed.get(key) ?? 0) + 1);
    });
    if (moved.length > 0) {
      setVersion((count) => count + 1);
    }
  };
  const reader = readerOf(sums);
  const tally: Tally = {
    amount: (key) => (version(), reader.amount(key)),
    keys: (prefix) => (version(), reader.keys(prefix)),
    changes: (key) => (version(), changed.get(key) ?? 0),
  };
  return { move, tally };
}

/** Runs `watch` for each row while it is in the list, under the caller's owner; what it returns is called once the row leaves or the owner goes. */
export function forEachRow(rows: RowReader, watch: (input: string) => () => void) {
  const watched = new Map<string, () => void>();
  createComputed(
    on(rows.order, (order) =>
      batch(() => {
        const kept = new Set(order);
        [...watched].filter(([input]) => !kept.has(input)).forEach(([input, dispose]) => {
          watched.delete(input);
          dispose();
        });
        order.filter((input) => !watched.has(input)).forEach((input) => watched.set(input, watch(input)));
      }),
    ),
  );
  onCleanup(() => watched.forEach((dispose) => dispose()));
}

/** Keeps the sums of what `contribution` says of each row; what it reads besides the row (settings, plugins) is tracked too. */
export function createTally(rows: RowReader, contribution: (entry: Entry) => Contribution): Tally {
  const { move, tally } = createMovingSums();
  const owner = getOwner();
  const watch = (input: string) =>
    createRoot((dispose) => {
      let share: Contribution = {};
      createComputed(() => {
        const entry = rows.row(input);
        const next = entry === undefined ? {} : contribution(entry);
        untrack(() => move(share, next));
        share = next;
      });
      onCleanup(() => move(share, {}));
      return dispose;
    }, owner);
  forEachRow(rows, watch);
  return tally;
}

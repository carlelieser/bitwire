// Apart from the screen so the keyboard behavior can be tested.

import type { HeaderRow } from "./model";

export const EMPTY_ROW: HeaderRow = { name: "", value: "" };

export function addRow(rows: readonly HeaderRow[]): HeaderRow[] {
  return [...rows, EMPTY_ROW];
}

export function removeRow(rows: readonly HeaderRow[], index: number): HeaderRow[] {
  return rows.filter((_, position) => position !== index);
}

export function editRow(rows: readonly HeaderRow[], index: number, change: Partial<HeaderRow>): HeaderRow[] {
  return rows.map((row, position) => (position === index ? { ...row, ...change } : row));
}

export type FocusTarget = { kind: "name"; index: number } | { kind: "add" };

export function focusAfterAdd(rowCount: number): FocusTarget {
  return { kind: "name", index: rowCount - 1 };
}

export function focusAfterRemove(rowCount: number, removed: number): FocusTarget {
  if (rowCount === 0) {
    return { kind: "add" };
  }
  return { kind: "name", index: Math.min(removed, rowCount - 1) };
}

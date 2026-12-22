import { describe, expect, it } from "vitest";

import { addRow, editRow, focusAfterAdd, focusAfterRemove, removeRow } from "./headerRows";

const rows = [{ name: "A", value: "1" }, { name: "B", value: "2" }, { name: "C", value: "3" }];

describe("header rows", () => {
  it("adds an empty row at the end and moves focus to its name", () => {
    const next = addRow(rows);

    expect(next).toHaveLength(4);
    expect(next[3]).toEqual({ name: "", value: "" });
    expect(focusAfterAdd(next.length)).toEqual({ kind: "name", index: 3 });
  });

  it("edits one row and leaves the others", () => {
    expect(editRow(rows, 1, { value: "x" })).toEqual([rows[0], { name: "B", value: "x" }, rows[2]]);
  });

  it("removes a row and focuses the one that took its place", () => {
    expect(removeRow(rows, 1).map((row) => row.name)).toEqual(["A", "C"]);
    expect(focusAfterRemove(2, 1)).toEqual({ kind: "name", index: 1 });
  });

  it("focuses the row before when the last one is removed", () => {
    expect(focusAfterRemove(2, 2)).toEqual({ kind: "name", index: 1 });
  });

  it("focuses Add header when no row is left", () => {
    expect(focusAfterRemove(0, 0)).toEqual({ kind: "add" });
  });
});

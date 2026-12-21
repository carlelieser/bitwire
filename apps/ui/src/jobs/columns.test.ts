import { describe, expect, it } from "vitest";

import {
  clampWidth,
  type ColumnKey,
  type ColumnLayout,
  defaultLayout,
  fitColumns,
  MAX_WIDTH,
  minWidth,
  moveColumn,
  neighbour,
  parseLayout,
  resizeColumn,
  serializeLayout,
  trackTemplate,
} from "./columns";

const keys = (layout: ColumnLayout): ColumnKey[] => layout.map((column) => column.key);
const widthOf = (layout: ColumnLayout, key: ColumnKey) => layout.find((column) => column.key === key)?.width;

describe("resizeColumn", () => {
  it("sets the width of one column", () => {
    const layout = resizeColumn(defaultLayout(), "name", 300);

    expect(widthOf(layout, "name")).toBe(300);
    expect(widthOf(layout, "size")).toBe(widthOf(defaultLayout(), "size"));
  });

  it("stops at the minimum width", () => {
    expect(widthOf(resizeColumn(defaultLayout(), "eta", 1), "eta")).toBe(minWidth("eta"));
    expect(widthOf(resizeColumn(defaultLayout(), "eta", -50), "eta")).toBe(minWidth("eta"));
  });

  it("stops at the maximum width", () => {
    expect(widthOf(resizeColumn(defaultLayout(), "name", 5000), "name")).toBe(MAX_WIDTH);
  });

  it("falls back to the default width for a number that is not one", () => {
    expect(clampWidth("name", Number.NaN)).toBe(widthOf(defaultLayout(), "name"));
  });
});

describe("moveColumn", () => {
  it("moves a column to where another is, and the ones between shift", () => {
    expect(keys(moveColumn(defaultLayout(), "name", "progress"))).toEqual(["size", "progress", "name", "speed", "eta", "state", "added"]);
    expect(keys(moveColumn(defaultLayout(), "added", "size"))).toEqual(["name", "added", "size", "progress", "speed", "eta", "state"]);
  });

  it("keeps every column and its width", () => {
    const resized = resizeColumn(defaultLayout(), "state", 200);
    const moved = moveColumn(resized, "state", "name");

    expect([...keys(moved)].sort()).toEqual([...keys(defaultLayout())].sort());
    expect(widthOf(moved, "state")).toBe(200);
  });

  it("changes nothing for a column moved onto itself", () => {
    const layout = defaultLayout();

    expect(moveColumn(layout, "size", "size")).toBe(layout);
  });
});

describe("neighbour", () => {
  it("finds the next shown column, none past the ends", () => {
    const shown: ColumnKey[] = ["name", "progress", "state"];

    expect(neighbour(shown, "name", 1)).toBe("progress");
    expect(neighbour(shown, "state", -1)).toBe("progress");
    expect(neighbour(shown, "name", -1)).toBeUndefined();
    expect(neighbour(shown, "state", 1)).toBeUndefined();
  });
});

describe("fitColumns", () => {
  it("keeps every column when there is room", () => {
    expect(fitColumns(defaultLayout(), 2000)).toEqual(defaultLayout());
  });

  it("drops the least telling columns first, in layout order", () => {
    const layout = moveColumn(defaultLayout(), "added", "name");

    expect(keys(fitColumns(layout, 690))).toEqual(["name", "size", "progress", "speed", "state"]);
    expect(keys(fitColumns(layout, 600))).toEqual(["name", "progress", "speed", "state"]);
  });

  it("never drops name, progress, or state", () => {
    expect(keys(fitColumns(defaultLayout(), 10))).toEqual(["name", "progress", "state"]);
  });

  it("narrows the columns it keeps toward their minimums, never below", () => {
    const narrowed = fitColumns(defaultLayout(), 400);

    expect(narrowed.reduce((sum, column) => sum + column.width, 0)).toBeLessThanOrEqual(400);
    expect(narrowed.every((column) => column.width >= minWidth(column.key))).toBe(true);
    expect(fitColumns(defaultLayout(), 10).map((column) => column.width)).toEqual([minWidth("name"), minWidth("progress"), minWidth("state")]);
  });
});

describe("trackTemplate", () => {
  it("lists one track per shown column and a last that takes the rest", () => {
    expect(trackTemplate(fitColumns(defaultLayout(), 2000).slice(0, 3))).toBe("200px 76px 120px minmax(0, 1fr)");
  });
});

describe("stored layouts", () => {
  it("round-trips order and widths", () => {
    const layout = moveColumn(resizeColumn(defaultLayout(), "name", 333), "state", "name");

    expect(parseLayout(serializeLayout(layout))).toEqual(layout);
  });

  it("is the default when nothing was stored", () => {
    expect(parseLayout(null)).toBeNull();
  });

  it.each([
    ["not JSON", "{oops"],
    ["not an object", "42"],
    ["another version", JSON.stringify({ version: 2, columns: defaultLayout() })],
    ["a missing column", JSON.stringify({ version: 1, columns: defaultLayout().slice(1) })],
    ["a repeated column", JSON.stringify({ version: 1, columns: [...defaultLayout().slice(1), { key: "size", width: 80 }] })],
    ["an unknown column", JSON.stringify({ version: 1, columns: [...defaultLayout().slice(1), { key: "gone", width: 80 }] })],
  ])("is rejected when it is %s", (_name, text) => {
    expect(parseLayout(text)).toBeNull();
  });

  it("clamps stored widths into range", () => {
    const stored = JSON.stringify({ version: 1, columns: defaultLayout().map((column) => ({ ...column, width: 1 })) });

    expect(parseLayout(stored)?.every((column) => column.width === minWidth(column.key))).toBe(true);
  });
});

import { describe, expect, it } from "vitest";

import {
  clampWidth,
  type ColumnKey,
  type ColumnLayout,
  defaultLayout,
  fitColumns,
  isHideable,
  isShown,
  shownColumns,
  toggleColumn,
  MAX_WIDTH,
  minWidth,
  moveColumn,
  neighbour,
  parseLayout,
  PROGRESS_ROOM_FOR_PERCENT,
  resizeColumn,
  STATE_ROOM_FOR_ACTION,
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

  it("gives State room for the countdown at its default width", () => {
    const iconButtonAndPadding = 74;
    const countdownText = 128;

    expect(widthOf(defaultLayout(), "state")).toBeGreaterThanOrEqual(iconButtonAndPadding + countdownText);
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
    expect(keys(moveColumn(defaultLayout(), "name", "progress"))).toEqual(["size", "progress", "name", "speed", "eta", "state", "added", "connections", "checksum"]);
    expect(keys(moveColumn(defaultLayout(), "added", "size"))).toEqual(["name", "added", "size", "progress", "speed", "eta", "state", "connections", "checksum"]);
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
    expect(fitColumns(defaultLayout(), 2000)).toEqual(shownColumns(defaultLayout()));
  });

  it("drops the least telling columns first, in layout order", () => {
    const layout = moveColumn(defaultLayout(), "added", "name");

    expect(keys(fitColumns(layout, 756))).toEqual(["name", "size", "progress", "speed", "state"]);
    expect(keys(fitColumns(layout, 666))).toEqual(["name", "progress", "speed", "state"]);
  });

  it("drops a column the person turned on last of those that can go", () => {
    const layout = toggleColumn(defaultLayout(), "connections");

    expect(keys(fitColumns(layout, 760))).toContain("connections");
    expect(keys(fitColumns(layout, 760))).not.toContain("added");
    expect(keys(fitColumns(layout, 10))).toEqual(["name", "progress", "state"]);
  });

  it("drops Checksum before Connections when both were turned on", () => {
    const layout = toggleColumn(toggleColumn(defaultLayout(), "connections"), "checksum");
    const kept = ["name", "progress", "state", "connections", "checksum"] as const;
    const keptWidth = kept.reduce((sum, key) => sum + (widthOf(layout, key) ?? 0), 0);

    expect(keys(fitColumns(layout, keptWidth))).toEqual(kept);
    expect(keys(fitColumns(layout, keptWidth - 1))).toEqual(["name", "progress", "state", "connections"]);
  });

  it("never drops name, progress, or state", () => {
    expect(keys(fitColumns(defaultLayout(), 10))).toEqual(["name", "progress", "state"]);
  });

  it("narrows Name first, down to its minimum, before Progress or State (P-167)", () => {
    const widths = fitColumns(defaultLayout(), 200 + 120 + 216 - 50).map((column) => column.width);

    expect(widths).toEqual([150, 120, 216]);
  });

  it("then narrows Progress toward its bar alone, still before State", () => {
    const widths = fitColumns(defaultLayout(), minWidth("name") + 120 + 216 - 40).map((column) => column.width);

    expect(widths).toEqual([minWidth("name"), 80, 216]);
  });

  it("narrows State last, cutting only its detail", () => {
    const widths = fitColumns(defaultLayout(), minWidth("name") + minWidth("progress") + 216 - 30).map((column) => column.width);

    expect(widths).toEqual([minWidth("name"), minWidth("progress"), 186]);
  });

  it("holds a name, a bar, and the state's icon and longest label in the 300 px the list has at 800 px with the detail pane open", () => {
    const paddingIconAndGap = 40;
    const longestLabelOnAnyFont = 100;
    const narrowest = fitColumns(defaultLayout(), 300);

    expect(narrowest.map((column) => column.width)).toEqual([112, 48, 140]);
    expect(minWidth("state")).toBeGreaterThanOrEqual(paddingIconAndGap + longestLabelOnAnyFont);
    expect(minWidth("progress")).toBeLessThan(PROGRESS_ROOM_FOR_PERCENT);
    expect(minWidth("state")).toBeLessThan(STATE_ROOM_FOR_ACTION);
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
    ["a repeated column", JSON.stringify({ version: 1, columns: [...defaultLayout().slice(1), { key: "size", width: 80 }] })],
    ["an unknown column", JSON.stringify({ version: 1, columns: [...defaultLayout().slice(1), { key: "gone", width: 80 }] })],
  ])("is rejected when it is %s", (_name, text) => {
    expect(parseLayout(text)).toBeNull();
  });

  it("keeps a layout stored before a column existed, and adds that column hidden at the end", () => {
    const old = defaultLayout().filter((column) => column.key !== "connections" && column.key !== "checksum");
    const stored = JSON.stringify({ version: 1, columns: moveColumn(resizeColumn(old, "size", 90), "state", "name") });
    const parsed = parseLayout(stored) as ColumnLayout;

    expect(keys(parsed)).toEqual(["state", "name", "size", "progress", "speed", "eta", "added", "connections", "checksum"]);
    expect(widthOf(parsed, "size")).toBe(90);
    expect(isShown(parsed, "connections")).toBe(false);
    expect(isShown(parsed, "checksum")).toBe(false);
  });

  it("clamps stored widths into range", () => {
    const stored = JSON.stringify({ version: 1, columns: defaultLayout().map((column) => ({ ...column, width: 1 })) });

    expect(parseLayout(stored)?.every((column) => column.width === minWidth(column.key))).toBe(true);
  });
});

describe("hiding columns", () => {
  it("hides Connections and Checksum by default and shows the other seven", () => {
    expect(keys(shownColumns(defaultLayout()))).toEqual(["name", "size", "progress", "speed", "eta", "state", "added"]);
    expect(isShown(defaultLayout(), "connections")).toBe(false);
    expect(isShown(defaultLayout(), "checksum")).toBe(false);
  });

  it("shows a hidden column where it was and hides a shown one", () => {
    const shown = toggleColumn(defaultLayout(), "connections");
    const hidden = toggleColumn(shown, "speed");

    expect(keys(shownColumns(shown))).toEqual(["name", "size", "progress", "speed", "eta", "state", "added", "connections"]);
    expect(keys(shownColumns(hidden))).toEqual(["name", "size", "progress", "eta", "state", "added", "connections"]);
    expect(keys(hidden)).toEqual(keys(defaultLayout()));
  });

  it("keeps a hidden column's width for when it comes back", () => {
    const resized = resizeColumn(defaultLayout(), "speed", 150);

    expect(widthOf(toggleColumn(toggleColumn(resized, "speed"), "speed"), "speed")).toBe(150);
  });

  it("never hides Name", () => {
    const layout = defaultLayout();

    expect(isHideable("name")).toBe(false);
    expect(toggleColumn(layout, "name")).toBe(layout);
  });

  it("stores which columns are hidden, and never reads Name as hidden", () => {
    const layout = toggleColumn(toggleColumn(defaultLayout(), "connections"), "added");
    const parsed = parseLayout(serializeLayout(layout)) as ColumnLayout;
    const tampered = JSON.stringify({ version: 1, columns: defaultLayout().map((column) => (column.key === "name" ? { ...column, isHidden: true } : column)) });

    expect(isShown(parsed, "added")).toBe(false);
    expect(isShown(parsed, "connections")).toBe(true);
    expect(isShown(parseLayout(tampered) as ColumnLayout, "name")).toBe(true);
  });

  it("does not fit a hidden column into the room", () => {
    expect(keys(fitColumns(defaultLayout(), 2000))).not.toContain("connections");
  });
});

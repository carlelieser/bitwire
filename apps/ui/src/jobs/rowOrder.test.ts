import { describe, expect, it } from "vitest";

import { canReorder, draggedIds, dropMove, reorderKey, slotAt, stepMove } from "./rowOrder";

const ids = ["a", "b", "c", "d"];
const queue = { kind: "queue", id: "q" } as const;

describe("canReorder", () => {
  it("allows reordering only in a queue view in its own order while connected", () => {
    expect(canReorder({ view: queue, sort: null, isDimmed: false, isSearching: false })).toBe(true);
    expect(canReorder({ view: queue, sort: { key: "name", direction: "ascending" }, isDimmed: false, isSearching: false })).toBe(false);
    expect(canReorder({ view: queue, sort: null, isDimmed: true, isSearching: false })).toBe(false);
    expect(canReorder({ view: queue, sort: null, isDimmed: false, isSearching: true })).toBe(false);
    expect(canReorder({ view: { kind: "all" }, sort: null, isDimmed: false, isSearching: false })).toBe(false);
    expect(canReorder({ view: { kind: "state", state: "queued" }, sort: null, isDimmed: false, isSearching: false })).toBe(false);
  });
});

describe("draggedIds", () => {
  it("drags the whole selection in list order when the row is in it, else the row alone", () => {
    expect(draggedIds(ids, new Set(["d", "b"]), "d")).toEqual(["b", "d"]);
    expect(draggedIds(ids, new Set(["d", "b"]), "a")).toEqual(["a"]);
  });
});

describe("dropMove", () => {
  it("puts the rows before the first other row at the slot, or last", () => {
    expect(dropMove(ids, ["d"], 0)).toEqual({ ids: ["d"], before: "a" });
    expect(dropMove(ids, ["a"], 3)).toEqual({ ids: ["a"], before: "d" });
    expect(dropMove(ids, ["a"], 4)).toEqual({ ids: ["a"], to: "bottom" });
    expect(dropMove(ids, ["a", "c"], 4)).toEqual({ ids: ["a", "c"], to: "bottom" });
  });

  it("skips the moving rows when choosing the row to go before", () => {
    expect(dropMove(ids, ["a", "b"], 3)).toEqual({ ids: ["a", "b"], before: "d" });
    expect(dropMove(ids, ["b", "c"], 0)).toEqual({ ids: ["b", "c"], before: "a" });
  });

  it("moves nothing when every row would stay where it is", () => {
    expect(dropMove(ids, ["b"], 1)).toBeUndefined();
    expect(dropMove(ids, ["b"], 2)).toBeUndefined();
    expect(dropMove(ids, ["b", "c"], 2)).toBeUndefined();
    expect(dropMove(ids, [], 0)).toBeUndefined();
  });

  it("gathers a scattered selection even when dropped among it", () => {
    expect(dropMove(ids, ["a", "c"], 2)).toEqual({ ids: ["a", "c"], before: "d" });
  });
});

describe("stepMove", () => {
  it("moves the selection one row up or down", () => {
    expect(stepMove(ids, new Set(["c"]), -1)).toEqual({ ids: ["c"], before: "b" });
    expect(stepMove(ids, new Set(["b"]), 1)).toEqual({ ids: ["b"], before: "d" });
    expect(stepMove(ids, new Set(["c"]), 1)).toEqual({ ids: ["c"], to: "bottom" });
    expect(stepMove(ids, new Set(["b", "c"]), -1)).toEqual({ ids: ["b", "c"], before: "a" });
  });

  it("stops at either end and without a selection", () => {
    expect(stepMove(ids, new Set(["a"]), -1)).toBeUndefined();
    expect(stepMove(ids, new Set(["c", "d"]), 1)).toBeUndefined();
    expect(stepMove(ids, new Set(), 1)).toBeUndefined();
  });
});

describe("slotAt", () => {
  it("rounds to the nearest gap and stays inside the list", () => {
    expect(slotAt(10, 36, 4)).toBe(0);
    expect(slotAt(20, 36, 4)).toBe(1);
    expect(slotAt(-50, 36, 4)).toBe(0);
    expect(slotAt(9999, 36, 4)).toBe(4);
  });
});

describe("reorderKey", () => {
  const key = (name: string, modifiers: Partial<KeyboardEvent> = {}) => reorderKey({ key: name, altKey: false, shiftKey: false, metaKey: false, ctrlKey: false, ...modifiers });

  it("maps Alt+↑ and Alt+↓", () => {
    expect(key("ArrowUp", { altKey: true })).toBe(-1);
    expect(key("ArrowDown", { altKey: true })).toBe(1);
  });

  it("leaves other keys and combinations alone", () => {
    expect(key("ArrowUp")).toBeUndefined();
    expect(key("ArrowUp", { altKey: true, shiftKey: true })).toBeUndefined();
    expect(key("Home", { altKey: true })).toBeUndefined();
  });
});

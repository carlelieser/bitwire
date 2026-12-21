import { describe, expect, it } from "vitest";

import { click, contextTarget, EMPTY, move, prune, selectAll } from "./selection";

const ids = ["a", "b", "c", "d"];
const plain = { toggle: false, range: false };

describe("selection", () => {
  it("selects one row on click, toggles with ⌘/Ctrl, and ranges with Shift", () => {
    const one = click(EMPTY, "b", plain, ids);
    const toggled = click(one, "d", { toggle: true, range: false }, ids);
    const ranged = click(one, "d", { toggle: false, range: true }, ids);

    expect([...one.selected]).toEqual(["b"]);
    expect([...toggled.selected]).toEqual(["b", "d"]);
    expect([...ranged.selected]).toEqual(["b", "c", "d"]);
    expect([...click(toggled, "d", { toggle: true, range: false }, ids).selected]).toEqual(["b"]);
  });

  it("moves with the arrows and extends with Shift", () => {
    const start = click(EMPTY, "b", plain, ids);

    expect([...move(start, 1, false, ids).selected]).toEqual(["c"]);
    expect([...move(move(start, 1, true, ids), 1, true, ids).selected]).toEqual(["b", "c", "d"]);
    expect([...move(EMPTY, 1, false, ids).selected]).toEqual(["a"]);
    expect(move(click(EMPTY, "d", plain, ids), 1, false, ids).focus).toBe("d");
  });

  it("selects all and forgets removed rows", () => {
    const all = selectAll(EMPTY, ids);
    const pruned = prune(click(all, "c", { toggle: false, range: true }, ids), (id) => id !== "c");

    expect(all.selected.size).toBe(4);
    expect(pruned.focus).toBeNull();
    expect(pruned.selected.has("c")).toBe(false);
  });
});

describe("contextTarget", () => {
  it("keeps the selection when the clicked row is in it", () => {
    const several = selectAll(EMPTY, ids);

    expect([...contextTarget(several, "c").selected]).toEqual(ids);
    expect(contextTarget(several, "c").focus).toBe("c");
  });

  it("selects only the clicked row when it was not selected", () => {
    const chosen = contextTarget(click(EMPTY, "a", plain, ids), "c");

    expect([...chosen.selected]).toEqual(["c"]);
    expect(chosen.anchor).toBe("c");
  });
});

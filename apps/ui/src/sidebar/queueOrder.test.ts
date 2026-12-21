import { describe, expect, it } from "vitest";

import { dropMove, slotAt, stepMove } from "./queueOrder";

const ids = ["a", "b", "c"];

describe("dropMove", () => {
  it("puts the queue before the one at the slot, or last", () => {
    expect(dropMove(ids, "c", 0)).toEqual({ id: "c", before: "a" });
    expect(dropMove(ids, "a", 2)).toEqual({ id: "a", before: "c" });
    expect(dropMove(ids, "a", 3)).toEqual({ id: "a", to: "bottom" });
  });

  it("moves nothing when the queue lands where it is", () => {
    expect(dropMove(ids, "b", 1)).toBeUndefined();
    expect(dropMove(ids, "b", 2)).toBeUndefined();
  });

  it("moves nothing outside the list or for a queue not in it", () => {
    expect(dropMove(ids, "a", -1)).toBeUndefined();
    expect(dropMove(ids, "a", 4)).toBeUndefined();
    expect(dropMove(ids, "default", 0)).toBeUndefined();
  });
});

describe("stepMove", () => {
  it("moves one place up or down", () => {
    expect(stepMove(ids, "b", -1)).toEqual({ id: "b", before: "a" });
    expect(stepMove(ids, "b", 1)).toEqual({ id: "b", to: "bottom" });
    expect(stepMove(ids, "a", 1)).toEqual({ id: "a", before: "c" });
  });

  it("stops at either end", () => {
    expect(stepMove(ids, "a", -1)).toBeUndefined();
    expect(stepMove(ids, "c", 1)).toBeUndefined();
  });
});

describe("slotAt", () => {
  it("counts the item middles above the pointer", () => {
    const middles = [10, 30, 50];
    expect(slotAt(middles, 5)).toBe(0);
    expect(slotAt(middles, 31)).toBe(2);
    expect(slotAt(middles, 60)).toBe(3);
  });
});

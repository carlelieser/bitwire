import { describe, expect, it } from "vitest";

import { isNavKey, moveFocus } from "./navigation";

const keys = ["all", "state:downloading", "state:queued", "queue:q1"];

describe("sidebar keyboard movement", () => {
  it("steps down and up", () => {
    expect(moveFocus(keys, "all", "ArrowDown")).toBe("state:downloading");
    expect(moveFocus(keys, "queue:q1", "ArrowUp")).toBe("state:queued");
  });

  it("stops at the ends instead of wrapping", () => {
    expect(moveFocus(keys, "all", "ArrowUp")).toBe("all");
    expect(moveFocus(keys, "queue:q1", "ArrowDown")).toBe("queue:q1");
  });

  it("jumps to the first and last", () => {
    expect(moveFocus(keys, "state:queued", "Home")).toBe("all");
    expect(moveFocus(keys, "state:queued", "End")).toBe("queue:q1");
  });

  it("starts at the first when focus is on none of them", () => {
    expect(moveFocus(keys, "queue:gone", "ArrowDown")).toBe("all");
  });

  it("answers nothing when there are no items, and knows its keys", () => {
    expect(moveFocus([], "all", "End")).toBeUndefined();
    expect(["ArrowDown", "Home", "a"].map(isNavKey)).toEqual([true, true, false]);
  });
});

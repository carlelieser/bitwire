import { describe, expect, it } from "vitest";

import { placed } from "./order";

describe("placed", () => {
  const order = ["a", "b", "c", "d"];

  it("moves to the top", () => {
    expect(placed(order, ["c"], { to: "top" })).toEqual(["c", "a", "b", "d"]);
  });

  it("moves to the bottom", () => {
    expect(placed(order, ["b", "a"], { to: "bottom" })).toEqual(["c", "d", "b", "a"]);
  });

  it("moves before a job", () => {
    expect(placed(order, ["d"], { before: "b" })).toEqual(["a", "d", "b", "c"]);
  });

  it("puts jobs from another queue at the bottom when nothing says where", () => {
    expect(placed(order, ["x"], {})).toEqual(["a", "b", "c", "d", "x"]);
  });
});

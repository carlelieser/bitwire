import { describe, expect, it } from "vitest";

import { notAppliedNotice } from "./notApplied";

describe("notAppliedNotice", () => {
  it("says nothing when every row's options were applied", () => {
    expect(notAppliedNotice([])).toBeUndefined();
  });

  it("names the rows, then counts the rest", () => {
    expect(notAppliedNotice(["a.iso"])).toBe("Options not applied to a.iso: already in downloads.");
    expect(notAppliedNotice(["a.iso", "b.iso", "c.iso", "d.iso"])).toBe("Options not applied to a.iso, b.iso and 2 more: already in downloads.");
  });
});

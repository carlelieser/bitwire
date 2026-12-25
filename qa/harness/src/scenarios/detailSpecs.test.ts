import { describe, expect, it } from "vitest";

import { expectedRequestText, segmentLabelFor } from "./detailSpecs.ts";

describe("segmentLabelFor", () => {
  it("names complete blocks out of all the cells drawn, with grouping", () => {
    expect(segmentLabelFor({ done: 1204, active: 6, failed: 2, missing: 588 })).toBe("1,204 of 1,800 blocks complete, 6 in progress, 2 failed");
  });

  it("leaves out counts that are zero", () => {
    expect(segmentLabelFor({ done: 3, missing: 7 })).toBe("3 of 10 blocks complete");
  });
});

describe("expectedRequestText", () => {
  it("gives the documented words for a job with no options of its own", () => {
    expect(expectedRequestText("User agent", "http://x/a")).toBe("Bitwire's own");
    expect(expectedRequestText("Connections", "http://x/a")).toBe("Default");
    expect(expectedRequestText("Link", "http://x/a")).toBe("http://x/a");
  });

  it("has no fixed text for a label the docs do not word", () => {
    expect(expectedRequestText("Last response", "http://x/a")).toBeUndefined();
  });
});

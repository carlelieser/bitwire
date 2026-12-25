import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { filesHolding } from "./guard";
import { PREVIEW_ONLY_MARKER } from "./marker";
import { SCENARIOS } from "./scenario";

describe("the guard that fails a release build holding the preview", () => {
  it("names each output file that holds the marker", () => {
    const bundle = { "assets/index.js": "const a = 1;", "assets/b.js": `x("${PREVIEW_ONLY_MARKER}")`, "assets/a.css": PREVIEW_ONLY_MARKER };

    expect(filesHolding(bundle, PREVIEW_ONLY_MARKER)).toEqual(["assets/a.css", "assets/b.js"]);
    expect(filesHolding({ "assets/index.js": "const a = 1;" }, PREVIEW_ONLY_MARKER)).toEqual([]);
  });

  it("has a marker that every fake engine carries, so a build that bundles one holds it", () => {
    expect(new FakeEngine(SCENARIOS.empty, 1_800_000_000).origin).toBe(PREVIEW_ONLY_MARKER);
    expect(PREVIEW_ONLY_MARKER.length).toBeGreaterThan(20);
  });
});

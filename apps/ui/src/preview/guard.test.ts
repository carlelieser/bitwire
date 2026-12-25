import { describe, expect, it } from "vitest";

import { PREVIEW_ONLY_MARKER as FROM_ENGINE } from "./engine";
import { filesHolding } from "./guard";
import { PREVIEW_ONLY_MARKER } from "./marker";

describe("the guard that keeps the preview out of the release build", () => {
  it("names each output file that holds the marker", () => {
    const bundle = { "assets/index.js": "const a = 1;", "assets/b.js": `x("${PREVIEW_ONLY_MARKER}")`, "assets/a.css": PREVIEW_ONLY_MARKER };

    expect(filesHolding(bundle, PREVIEW_ONLY_MARKER)).toEqual(["assets/a.css", "assets/b.js"]);
    expect(filesHolding({ "assets/index.js": "const a = 1;" }, PREVIEW_ONLY_MARKER)).toEqual([]);
  });

  it("finds a marker the preview itself exports, so a shipped import of the preview is caught", () => {
    expect(FROM_ENGINE).toBe(PREVIEW_ONLY_MARKER);
    expect(PREVIEW_ONLY_MARKER.length).toBeGreaterThan(20);
  });
});

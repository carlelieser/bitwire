import { describe, expect, it } from "vitest";

import { paramsRefusal } from "./schemaCheck";

const URL = "https://example.com/a.zip";

describe("paramsRefusal", () => {
  it("takes a plugin add as the engine's schema defines it", () => {
    const entry = { input: URL, answers: { "plugin:dev.gh/releases": { quality: "720p", count: 3 } }, stepOptions: { "plugin:dev.gh/unpack": { keep: true } }, mime: "application/zip", suggestedName: "a.zip", size: 12 };

    expect(paramsRefusal("job.add", { inputs: [entry, URL], options: { start: "paused", stepOptions: { "plugin:dev.gh/pack": { level: 7 } } } })).toBeUndefined();
  });

  it("names where a field the engine does not take, a missing one, or a value of the wrong type is", () => {
    expect(paramsRefusal("job.add", { inputs: [{ input: URL, zz: 1 }] })).toBe("params.inputs[0]");
    expect(paramsRefusal("job.add", { inputs: [URL], options: { startAt: 1 } })).toBe("params.options.startAt");
    expect(paramsRefusal("job.add", { options: {} })).toBe("params.inputs");
    expect(paramsRefusal("job.add", { inputs: [URL], onDuplicate: "later" })).toBe("params.onDuplicate");
    expect(paramsRefusal("job.add", { inputs: [{ input: URL, answers: { "plugin:a.b/c": { f: null } } }] })).toBe("params.inputs[0]");
  });
});

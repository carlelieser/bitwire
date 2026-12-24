import { describe, expect, it } from "vitest";

import { limitRefused } from "../preview/fakeLimits";
import { refused } from "../preview/refusals";
import { limitRefusal } from "./refusal";

const RANGE = { name: "outOfRange", min: 1_000, max: 100_000_000_000 } as const;

describe("limitRefusal", () => {
  it("words a limit out of range from the rule's bounds, not the engine's text", () => {
    expect(limitRefusal(limitRefused("download", RANGE))).toBe("Enter a speed from 1 KB/s to 100 GB/s.");
  });

  it("words a preset out of range", () => {
    expect(limitRefusal(limitRefused("limits.presets", RANGE))).toBe("Each preset must be from 1 KB/s to 100 GB/s.");
  });

  it("words too many presets and a value that is not a rate", () => {
    expect(limitRefusal(limitRefused("limits.presets", { name: "tooManyPresets", max: 8 }))).toBe("Keep at most 8 presets.");
    expect(limitRefusal(limitRefused("limits.download", { name: "notARate" }))).toBe("Enter a speed such as 5 or 500k.");
  });

  it("leaves a refusal with no rule, such as a fixed key, and other errors to the caller", () => {
    expect(limitRefusal(refused({ kind: "invalid_input" }, "fixed"))).toBeUndefined();
    expect(limitRefusal(refused({ kind: "busy", field: "download", rule: RANGE }, "busy"))).toBeUndefined();
    expect(limitRefusal(new Error("closed"))).toBeUndefined();
  });

  it("leaves another setting's rule, such as the history's, to its own wording", () => {
    const range = { unit: "days", min: 1, max: 36_500 } as const;
    const retention = { kind: "invalid_input", field: "history.retention", rule: { name: "tooLarge", range } } as const;
    expect(limitRefusal(refused(retention, "too large"))).toBeUndefined();
  });
});

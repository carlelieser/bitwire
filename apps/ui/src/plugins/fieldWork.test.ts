// A list or map field is checked on every edit, so the work of checking it
// is bounded for the whole field, not per entry (PLUGINS §7.5): its entries
// share one budget of pattern steps, and without a pattern they cost none;
// each entry, key, and value is at most 4,096 characters. Counted in steps,
// never in time.

import { describe, expect, it } from "vitest";

import { fieldOf } from "./decodeFields";
import { compilePattern, PATTERN_BOUNDS } from "./patternMatch";
import type { Field, MapRows } from "./schema";
import { checkValueCounted } from "./validate";

const SLOW = "(a|aa){41}x$";

function field(raw: Record<string, unknown>): Field {
  const read = fieldOf({ id: "f", label: "F", ...raw }, "field");
  if (read === undefined) {
    throw new Error(`the field ${JSON.stringify(raw)} was refused`);
  }
  return read;
}

/** One position of a match visits each state at most twice, so a run stops within that of its budget. */
const overshoot = (pattern: string) => 2 * (compilePattern(pattern)?.size ?? Number.POSITIVE_INFINITY);

describe("the work of checking one list or map field", () => {
  it("stops checking 1,000 matching entries of 4,096 characters once the field's budget is spent", () => {
    const checked = checkValueCounted(field({ type: "list", pattern: "^a*$", maxItems: 1_000 }), Array.from({ length: 1_000 }, () => "a".repeat(4_096)));
    expect(checked.problem).toEqual({ kind: "tooMuchWork", steps: PATTERN_BOUNDS.fieldSteps });
    expect(checked.steps).toBeLessThanOrEqual(PATTERN_BOUNDS.fieldSteps + overshoot("^a*$"));
  });

  it("passes 1,000 entries of 4,096 characters without a pattern, taking no steps", () => {
    const checked = checkValueCounted(field({ type: "list", maxItems: 1_000 }), Array.from({ length: 1_000 }, () => "a".repeat(4_096)));
    expect(checked).toEqual({ steps: 0 });
  });

  it("charges every entry against one budget and stops when it is spent", () => {
    const entries = Array.from({ length: 16 }, () => `${"a".repeat(1_000)}x`);
    const checked = checkValueCounted(field({ type: "list", pattern: SLOW, maxItems: 16 }), entries);
    expect(checked.problem).toEqual({ kind: "tooMuchWork", steps: PATTERN_BOUNDS.fieldSteps });
    expect(checked.steps).toBeGreaterThan(PATTERN_BOUNDS.fieldSteps);
    expect(checked.steps).toBeLessThanOrEqual(PATTERN_BOUNDS.fieldSteps + overshoot(SLOW));
  });

  it("charges a map's keys against the same kind of budget", () => {
    const rows: MapRows = Array.from({ length: 16 }, (_, index) => [`${index}${"a".repeat(1_000)}x`, ""]);
    const checked = checkValueCounted(field({ type: "map", keyPattern: SLOW, maxItems: 16 }), rows);
    expect(checked.problem).toEqual({ kind: "tooMuchWork", steps: PATTERN_BOUNDS.fieldSteps });
    expect(checked.steps).toBeLessThanOrEqual(PATTERN_BOUNDS.fieldSteps + overshoot(SLOW));
  });

  it("checks 1,000 short entries in full within the budget", () => {
    const entries = Array.from({ length: 1_000 }, (_, index) => `item-${index}`);
    const checked = checkValueCounted(field({ type: "list", pattern: "^[a-z]+-\\d+$", maxItems: 1_000 }), entries);
    expect(checked.problem).toBeUndefined();
    expect(checked.steps).toBeGreaterThan(0);
    expect(checked.steps).toBeLessThanOrEqual(PATTERN_BOUNDS.fieldSteps);
  });

  it("charges nothing for a map's values, up to 4,096 characters each", () => {
    const keyed = (value: string) => checkValueCounted(field({ type: "map", keyPattern: "^[a-z]+$" }), { key: value });
    expect(keyed("").problem).toBeUndefined();
    expect(keyed("v".repeat(4_096))).toEqual(keyed(""));
  });

  it("refuses a 100 KB entry, key, or value as too long before any step, with a pattern or without", () => {
    const hostile = `\u202E<b>${"\u202E".repeat(100_000)}</b>`;
    const tooLong = (kind: string, index: number) => ({ problem: { kind, index, max: 4_096 }, steps: 0 });
    expect(checkValueCounted(field({ type: "list", pattern: SLOW }), [hostile])).toEqual(tooLong("itemTooLong", 0));
    expect(checkValueCounted(field({ type: "list" }), ["a", hostile])).toEqual(tooLong("itemTooLong", 1));
    expect(checkValueCounted(field({ type: "map" }), [[hostile, "v"]])).toEqual(tooLong("keyTooLong", 0));
    expect(checkValueCounted(field({ type: "map" }), [["a", "v"], ["b", hostile]])).toEqual(tooLong("valueTooLong", 1));
  });

  it("names the first refused key, empty or not in the form, in order", () => {
    const rows: MapRows = [["ok", "1"], ["Bad", "2"], ["", "3"]];
    expect(checkValueCounted(field({ type: "map", keyPattern: "^[a-z]+$" }), rows).problem).toEqual({ kind: "keyPattern", index: 1 });
  });
});

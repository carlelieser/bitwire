// Patterns come from untrusted plugins and are compiled when a description
// is read and matched on every edit, so both are bounded in work done, not
// in time: compiling counts each step it takes, matching each state visit.

import { describe, expect, it } from "vitest";

import { MAX_PATTERN_CHARS } from "./pattern";
import { compileCounted, PATTERN_BOUNDS, runPattern } from "./patternMatch";

/** Reading the tree visits each node once, and building takes at most the size bound. */
const MOST_WORK = 2 * MAX_PATTERN_CHARS + PATTERN_BOUNDS.size;

const ADVERSARIAL = [
  "(((){1000}){1000}){1000}",
  "((){1000}){1000}",
  "((a{0}){1000}){1000}",
  "((?:){1000}){1000}",
  "(a{0}|b{0}){1000}",
  "((a|b|c|d|e|f|g|h){1000}){1000}",
  "(.?){1000}x$",
  "(a*)*{0}",
  "((a?){1000})*",
  "(()()()()()()()()()()){1000}",
  "a{1000}a{1000}a{1000}a{1000}a{1000}",
];

describe("pattern work", () => {
  it.each(ADVERSARIAL)("compiles %s within the work bound", (source) => {
    expect(compileCounted(source).work).toBeLessThanOrEqual(MOST_WORK);
  });

  it("refuses repeats of items that add no states once their count multiplies past the size bound", () => {
    expect(compileCounted("((){1000}){1000}").matcher).toBeUndefined();
    expect(compileCounted("((a{0}){1000}){1000}").matcher).toBeUndefined();
  });

  it("keeps a pattern whose size fits the bound", () => {
    expect(compileCounted("(){1000}", 100).matcher?.size).toBe(1_002);
  });
});

describe("pattern steps", () => {
  const RUNS: [string, number, string][] = [
    ["(.?){500}x$", 400, "a".repeat(400)],
    ["^(a|a)*$", 4_096, `${"a".repeat(4_095)}!`],
    ["^(a+)+$", 4_096, `${"a".repeat(4_095)}!`],
    ["(a?){100}a{100}", 1_000, "a".repeat(1_000)],
    ["[^x]*[^x]*[^x]*[^x]*y", 4_096, "z".repeat(4_096)],
  ];

  it.each(RUNS)("matches %s on %i characters within size × (length + 1) steps", (source, maxLength, text) => {
    const matcher = compileCounted(source, maxLength).matcher;
    expect(matcher).toBeDefined();
    if (matcher === undefined) {
      return;
    }
    const steps = runPattern(matcher, text).steps;
    expect(steps).toBeLessThanOrEqual(matcher.size * ([...text].length + 1));
    expect(steps).toBeLessThanOrEqual(PATTERN_BOUNDS.steps);
  });

  it("refuses a pattern whose size times its field's longest text passes the step bound", () => {
    expect(compileCounted("(.?){500}x$", PATTERN_BOUNDS.textLength).matcher).toBeUndefined();
  });

  it("does not match a text longer than the field allows, and takes no steps for it", () => {
    const matcher = compileCounted("a*", 3).matcher;
    expect(matcher && runPattern(matcher, "aaaa")).toEqual({ isMatch: false, steps: 0, isOverBudget: false });
  });
});

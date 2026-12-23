// Patterns come from untrusted plugins and are compiled when a description
// is read, so compiling is bounded in work done, not in time: it counts
// each step it takes.

import { describe, expect, it } from "vitest";

import { MAX_PATTERN_CHARS } from "./pattern";
import { compileCounted, MAX_PATTERN_SIZE } from "./patternMatch";

/** Reading the tree visits each node once, and building takes at most the size bound. */
const MOST_WORK = 2 * MAX_PATTERN_CHARS + MAX_PATTERN_SIZE;

const ADVERSARIAL = [
  "(((){1000}){1000}){1000}",
  "((){1000}){1000}",
  "((a{0}){1000}){1000}",
  "((?:){1000}){1000}",
  "(a{0}|b{0}){1000}",
  "((a|b|c|d|e|f|g|h){1000}){1000}",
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
    const compiled = compileCounted("(){1000}");
    expect(compiled.matcher).toBeDefined();
    expect(compiled.work).toBeLessThanOrEqual(MOST_WORK);
  });
});

// The client reads `when` predicates and patterns as the cases shared with
// the engine say (api/plugin-ui-cases.json), so the two cannot drift.

import { describe, expect, it } from "vitest";

import sharedCases from "../../../../api/plugin-ui-cases.json";
import { holds, isShownFor, type JobFacts, type PredicateScope, type PredicateSettings } from "./evaluate";
import { compilePattern, matches } from "./patternMatch";
import { parsePredicate } from "./predicate";

interface PredicateCase {
  about: string;
  when: string;
  context: PredicateScope;
  holds: boolean;
}

interface ActionCase {
  about: string;
  when?: string;
  jobs: JobFacts[];
  settings?: PredicateSettings;
  shown: boolean;
}

interface PatternCase {
  pattern: string;
  /** The field's longest text; 4,096 when not given. */
  maxLength?: number;
  text?: string;
  matches?: boolean;
  isRefused?: boolean;
}

const cases = sharedCases as unknown as {
  predicates: PredicateCase[];
  actions: ActionCase[];
  patterns: PatternCase[];
};

describe("shared plugin UI cases", () => {
  it.each(cases.predicates)("predicate: $about ($when)", (entry) => {
    expect(holds(parsePredicate(entry.when), entry.context)).toBe(entry.holds);
  });

  it.each(cases.actions)("action: $about", (entry) => {
    const predicate = entry.when === undefined ? undefined : parsePredicate(entry.when);
    expect(isShownFor(predicate, entry.jobs, entry.settings)).toBe(entry.shown);
  });

  it.each(cases.patterns)("pattern: $pattern", (entry) => {
    const matcher = compilePattern(entry.pattern, entry.maxLength);
    if (entry.isRefused === true) {
      expect(matcher).toBeUndefined();
    } else {
      expect(matcher && matches(matcher, entry.text ?? "")).toBe(entry.matches);
    }
  });
});

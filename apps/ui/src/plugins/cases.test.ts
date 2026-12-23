// The client reads `when` predicates and patterns as the cases shared with
// the engine say (api/plugin-ui-cases.json), so the two cannot drift.

import { describe, expect, it } from "vitest";

import sharedCases from "../../../../api/plugin-ui-cases.json";
import { holds, isShownFor, type JobFacts, type PredicateScope, type PredicateSettings } from "./evaluate";
import { compilePattern, matches } from "./patternMatch";
import { parsePredicate } from "./predicate";

/** A job as the cases write it: keys named as predicates read them (`job.paused_reason`, `job.tag.<name>`). */
type CaseJob = Omit<JobFacts, "pausedReason" | "tags"> & { paused_reason?: string; tag: Record<string, boolean> };

interface CaseContext {
  job?: CaseJob;
  selection?: { count: number };
  settings?: PredicateSettings;
}

interface PredicateCase {
  about: string;
  when: string;
  context: CaseContext;
  holds: boolean;
}

interface ActionCase {
  about: string;
  when?: string;
  jobs: CaseJob[];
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

function factsOf(job: CaseJob): JobFacts {
  const { paused_reason: pausedReason, tag, ...rest } = job;
  const tags = Object.keys(tag).filter((name) => tag[name] === true);
  return { ...rest, tags, ...(pausedReason === undefined ? {} : { pausedReason }) };
}

function scopeOf(context: CaseContext): PredicateScope {
  return {
    ...(context.job === undefined ? {} : { job: factsOf(context.job) }),
    ...(context.selection === undefined ? {} : { selectionCount: context.selection.count }),
    ...(context.settings === undefined ? {} : { settings: context.settings }),
  };
}

describe("shared plugin UI cases", () => {
  it.each(cases.predicates)("predicate: $about ($when)", (entry) => {
    expect(holds(parsePredicate(entry.when), scopeOf(entry.context))).toBe(entry.holds);
  });

  it.each(cases.actions)("action: $about", (entry) => {
    const predicate = entry.when === undefined ? undefined : parsePredicate(entry.when);
    expect(isShownFor(predicate, entry.jobs.map(factsOf), entry.settings)).toBe(entry.shown);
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

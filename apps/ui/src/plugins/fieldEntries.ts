// The checks of a `list` field's entries and a `map` field's keys
// (PLUGINS §7.5). They run on every edit, so one field's checks are bounded
// as a whole: all its pattern matches share one budget of `fieldSteps`. A
// field without a pattern costs no steps, however much text it holds.

import { PATTERN_BOUNDS, runPattern } from "./patternMatch";
import type { ListField, MapField, Pattern } from "./schema";
import type { FieldProblem } from "./fieldProblem";

/** The steps one field's pattern matches have taken, against the field's one budget. */
export class Meter {
  steps = 0;

  constructor(private readonly budget: number = PATTERN_BOUNDS.fieldSteps) {}

  /** Whether the text fits the pattern; `undefined` once the budget is spent. */
  fits(pattern: Pattern | undefined, text: string): boolean | undefined {
    if (pattern === undefined) {
      return true;
    }
    const run = runPattern(pattern.matcher, text, this.budget - this.steps);
    this.steps += run.steps;
    return run.isOverBudget ? undefined : run.isMatch;
  }
}

/** How entries or keys are checked, and the problem a refused one is. */
interface EntryRule {
  pattern: Pattern | undefined;
  isEmptyRefused: boolean;
  problemAt: (index: number) => FieldProblem;
}

/** The first entry the rule refuses; `tooMuchWork` once the field's budget is spent. */
function checkEntries(rule: EntryRule, entries: readonly string[], meter: Meter): FieldProblem | undefined {
  for (const [index, entry] of entries.entries()) {
    const isFit = rule.isEmptyRefused && entry === "" ? false : meter.fits(rule.pattern, entry);
    if (isFit === undefined) {
      return { kind: "tooMuchWork", steps: PATTERN_BOUNDS.fieldSteps };
    }
    if (!isFit) {
      return rule.problemAt(index);
    }
  }
  return undefined;
}

export function checkList(field: ListField, items: readonly string[], meter: Meter): FieldProblem | undefined {
  if (items.length > field.maxItems) {
    return { kind: "tooMany", max: field.maxItems };
  }
  return checkEntries({ pattern: field.pattern, isEmptyRefused: false, problemAt: (index) => ({ kind: "itemPattern", index }) }, items, meter);
}

/** The index of the first key that an earlier one already is. */
function firstRepeated(keys: readonly string[]): number | undefined {
  const seen = new Set<string>();
  for (const [index, key] of keys.entries()) {
    if (seen.has(key)) {
      return index;
    }
    seen.add(key);
  }
  return undefined;
}

/** Only a map's keys have a pattern; its values cost no steps. */
export function checkMap(field: MapField, entries: readonly [string, string][], meter: Meter): FieldProblem | undefined {
  if (entries.length > field.maxItems) {
    return { kind: "tooMany", max: field.maxItems };
  }
  const keys = entries.map(([key]) => key);
  const badKey = checkEntries({ pattern: field.keyPattern, isEmptyRefused: true, problemAt: (index) => ({ kind: "keyPattern", index }) }, keys, meter);
  if (badKey !== undefined) {
    return badKey;
  }
  const duplicate = firstRepeated(keys);
  return duplicate === undefined ? undefined : { kind: "duplicateKey", index: duplicate };
}

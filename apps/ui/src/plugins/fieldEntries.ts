// The checks of a `list` field's entries and a `map` field's keys and
// values (PLUGINS §7.5): each at most 4,096 characters. They run on every
// edit, so one field's checks are bounded as a whole: all its pattern
// matches share one budget of `fieldSteps`. A field without a pattern costs
// no steps.

import { PATTERN_BOUNDS, runPattern } from "./patternMatch";
import type { ListField, MapField, Pattern } from "./schema";
import type { FieldProblem } from "./fieldProblem";
import { TEXT_BOUNDS } from "./text";

const ENTRY_LENGTH = TEXT_BOUNDS.input;

const isTooLong = (text: string) => [...text].length > ENTRY_LENGTH;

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
  tooLongAt: (index: number) => FieldProblem;
}

/** The first entry the rule refuses, by its length before its pattern; `tooMuchWork` once the field's budget is spent. */
function checkEntries(rule: EntryRule, entries: readonly string[], meter: Meter): FieldProblem | undefined {
  for (const [index, entry] of entries.entries()) {
    if (isTooLong(entry)) {
      return rule.tooLongAt(index);
    }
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
  const rule = { pattern: field.pattern, isEmptyRefused: false, problemAt: (index: number) => ({ kind: "itemPattern", index }) as const, tooLongAt: (index: number) => ({ kind: "itemTooLong", index, max: ENTRY_LENGTH }) as const };
  return checkEntries(rule, items, meter);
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

/** Only a map's keys have a pattern; its values cost no steps and are checked by length alone, once the keys pass. */
export function checkMap(field: MapField, entries: readonly [string, string][], meter: Meter): FieldProblem | undefined {
  if (entries.length > field.maxItems) {
    return { kind: "tooMany", max: field.maxItems };
  }
  const keys = entries.map(([key]) => key);
  const rule = { pattern: field.keyPattern, isEmptyRefused: true, problemAt: (index: number) => ({ kind: "keyPattern", index }) as const, tooLongAt: (index: number) => ({ kind: "keyTooLong", index, max: ENTRY_LENGTH }) as const };
  const badKey = checkEntries(rule, keys, meter);
  if (badKey !== undefined) {
    return badKey;
  }
  const duplicate = firstRepeated(keys);
  if (duplicate !== undefined) {
    return { kind: "duplicateKey", index: duplicate };
  }
  const longValue = entries.findIndex(([, value]) => isTooLong(value));
  return longValue === -1 ? undefined : { kind: "valueTooLong", index: longValue, max: ENTRY_LENGTH };
}

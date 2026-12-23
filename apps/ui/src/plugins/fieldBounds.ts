// A field whose own bounds cannot all hold (PLUGINS §7.5) is refused with
// its document: no value could pass it, and a default that fails its own
// rules would be offered to the user as if it were valid.

import type { Field } from "./schema";
import { checkValue } from "./validate";

/** The key that contradicts the rest of the field, or `undefined` when its bounds can all hold. */
function boundProblem(field: Field): string | undefined {
  if (field.type === "string" && (field.minLength ?? 0) > field.maxLength) {
    return "minLength";
  }
  if (field.type !== "number") {
    return undefined;
  }
  const isReversed = field.min !== undefined && field.max !== undefined && field.min > field.max;
  if (isReversed) {
    return "min";
  }
  return field.step !== undefined && field.step <= 0 ? "step" : undefined;
}

/** The key that is wrong: a bound against another, or a default its own field refuses. */
export function contradiction(field: Field): string | undefined {
  const bound = boundProblem(field);
  if (bound !== undefined || !("default" in field) || field.default === undefined) {
    return bound;
  }
  const choices = "options" in field && field.options.kind === "fixed" ? field.options.choices : undefined;
  return checkValue(field, field.default, choices) === undefined ? undefined : "default";
}

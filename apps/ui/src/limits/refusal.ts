// The words for a speed limit the engine refused, built from the refusal's
// `data.field` and `data.rule` (ARCHITECTURE §9.3), never from its message.

import { EngineError } from "../engine/errors";
import type { LimitField, LimitRule } from "../engine/rpc.gen";
import { formatRate } from "./rate";

const isPreset = (field: LimitField) => field === "limits.presets";

function outOfRange(field: LimitField, min: number, max: number): string {
  const subject = isPreset(field) ? "A preset" : "A speed limit";
  return `${subject} must be from ${formatRate(min)} to ${formatRate(max)}.`;
}

function wording(field: LimitField, rule: LimitRule): string {
  switch (rule.name) {
    case "outOfRange":
      return outOfRange(field, rule.min, rule.max);
    case "tooManyPresets":
      return `At most ${rule.max} presets can be kept.`;
    case "notARate":
      return isPreset(field) ? "A preset must be a speed, such as 5 MB." : "That isn't a speed. Enter a number, such as 5 or 1.5.";
  }
}

/** The wording for a refused speed limit; `undefined` when the engine's refusal is not one it knows the rule of. */
export function limitRefusal(error: unknown): string | undefined {
  const data = error instanceof EngineError ? error.data : undefined;
  if (data?.kind !== "invalid_input" || data.field === undefined || data.rule === undefined) {
    return undefined;
  }
  return wording(data.field, data.rule);
}

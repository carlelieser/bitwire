// The window's words for a refused speed limit (FEATURES §5 "Engine errors"),
// built from the refusal's field and rule, never from the engine's message.

import { engineData } from "../engine/errors";
import type { ErrorField, LimitRule } from "../engine/rpc.gen";
import { formatRate } from "./rate";

const EXAMPLE = "such as 5 or 500k";

function isPresetField(field: ErrorField): boolean {
  return field === "limits.presets";
}

/** The wording for a limit that broke `rule`; the checks the window makes before sending use it too. */
export function limitProblem(field: ErrorField, rule: LimitRule): string {
  switch (rule.name) {
    case "outOfRange":
      return `${isPresetField(field) ? "Each preset must be" : "Enter a speed"} from ${formatRate(rule.min)} to ${formatRate(rule.max)}.`;
    case "tooManyPresets":
      return `Keep at most ${rule.max} presets.`;
    case "notARate":
      return `Enter ${isPresetField(field) ? "a preset" : "a speed"} ${EXAMPLE}.`;
  }
}

/** The wording for a refused limit; `undefined` when `error` is not a refusal the window knows, so the caller shows the engine's message. */
export function limitRefusal(error: unknown): string | undefined {
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.field === undefined || data.rule === undefined) {
    return undefined;
  }
  return limitProblem(data.field, data.rule);
}

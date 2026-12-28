// The window's words for a refused speed limit (FEATURES §5 "Engine errors"),
// built from the refusal's field and rule, or from the layer that locks the
// setting, never from the engine's message.

import { engineData } from "../engine/errors";
import { lockedRefusal } from "../engine/locked";
import type { ErrorField, LimitRule, RefusedRule } from "../engine/rpc.gen";
import { message } from "../i18n";
import { formatRate } from "./rate";

function isPresetField(field: ErrorField): boolean {
  return field === "limits.presets";
}

/** The wording for a limit that broke `rule`; the checks the window makes before sending use it too. */
export function limitProblem(field: ErrorField, rule: LimitRule): string {
  switch (rule.name) {
    case "outOfRange":
      return message(isPresetField(field) ? "limits-preset-out-of-range" : "limits-out-of-range", { min: formatRate(rule.min), max: formatRate(rule.max) });
    case "tooManyPresets":
      return message("limits-too-many-presets", { max: rule.max });
    case "notARate":
      return message(isPresetField(field) ? "limits-preset-not-a-rate" : "limits-not-a-rate");
  }
}

function isLimitRule(rule: RefusedRule): rule is LimitRule {
  return rule.name === "outOfRange" || rule.name === "tooManyPresets" || rule.name === "notARate";
}

/** The wording for a refused limit, or for a setting that a variable, a flag, or the policy locks; `undefined` when `error` is not a refusal the window knows, so the caller shows the engine's message. */
export function limitRefusal(error: unknown): string | undefined {
  const locked = lockedRefusal(error);
  if (locked !== undefined) {
    return locked;
  }
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.field === undefined || data.rule === undefined || !isLimitRule(data.rule)) {
    return undefined;
  }
  return limitProblem(data.field, data.rule);
}

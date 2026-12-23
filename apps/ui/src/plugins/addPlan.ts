// What `job.planSteps` answers (ARCHITECTURE §9.2): for each row, the plugin
// steps the rules would give its job. Anything malformed is left out. Pure.

import { isObject } from "./json";
import { isExtensionName, isPluginId } from "./pluginId";
import type { PlannedStep, StepScope } from "./wire";

/** The most rows one question takes. */
export const MAX_PLAN_ROWS = 500;

/** The most steps one row's answer names. */
export const MAX_PLAN_STEPS = 16;

const SCOPES: ReadonlySet<string> = new Set(["resource", "job", "batch"]);

function stepOf(raw: unknown): PlannedStep[] {
  const step = isObject(raw) ? raw : {};
  const { pluginId, extension, scope } = step;
  const isNamed = isPluginId(pluginId) && isExtensionName(extension);
  return isNamed && SCOPES.has(scope as string) ? [{ pluginId, extension, scope: scope as StepScope }] : [];
}

function rowOf(raw: unknown): PlannedStep[] {
  const steps = isObject(raw) && Array.isArray(raw["steps"]) ? raw["steps"] : [];
  return steps.slice(0, MAX_PLAN_STEPS).flatMap(stepOf);
}

/** The steps of each of `count` rows, in order; a row the answer leaves out has none. */
export function plannedRows(result: unknown, count: number): PlannedStep[][] {
  const rows = isObject(result) && Array.isArray(result["rows"]) ? result["rows"] : [];
  return Array.from({ length: count }, (_, index) => rowOf(rows[index]));
}
